// A WebGPU canvas for Rust Brushwork frames: it draws what `WasmBrushworkEngine.instanceBytes()`
// and `paramsF32()` return with the canonical `brushwork_strokes.wgsl` (premultiplied strokes over a
// transparent `rgba16float` canvas) and `brushwork_present.wgsl` (that canvas onto the page).
//
// Every surface on the page shares one GPU device, which lives as long as the page does.
//
// Failures while setting up reject `createBrushworkSurface`. WebGPU reports a bad frame only after
// `paint` has returned, so that error is logged at once and thrown by every later `paint`.

const STRIDE = 48; // BRUSHWORK_INSTANCE_STRIDE_BYTES
const PARAMS_FLOATS = 24; // BRUSHWORK_PARAMS_F32_COUNT
const FRAME_FLOATS = 4; // FrameUniforms: resolution.xy, time, dt
const FIRST_INSTANCES = 4096;
const STROKES_FORMAT = 'rgba16float';

const INSTANCE_LAYOUT = {
  arrayStride: STRIDE,
  stepMode: 'instance',
  attributes: [
    { shaderLocation: 0, offset: 0, format: 'float32x2' }, // p0
    { shaderLocation: 1, offset: 8, format: 'float32x2' }, // p1
    { shaderLocation: 2, offset: 16, format: 'float32x2' }, // size_depth
    { shaderLocation: 3, offset: 24, format: 'unorm8x4' }, // color
    { shaderLocation: 4, offset: 28, format: 'unorm8x4' }, // brush
    { shaderLocation: 5, offset: 32, format: 'float32x2' }, // motion
    { shaderLocation: 6, offset: 40, format: 'unorm8x4' }, // taper
    { shaderLocation: 7, offset: 44, format: 'unorm8x4' }, // material
  ],
};

const PREMULTIPLIED_OVER = { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' };

let shared = null; // Promise<{ device, lost }>

function fail(message, cause) {
  return new Error(`Brushwork surface: ${message}`, cause ? { cause } : undefined);
}

async function requestDevice() {
  const gpu = globalThis.navigator?.gpu;
  if (!gpu) throw fail('WebGPU is not available (it needs a WebGPU browser on https:// or localhost).');
  const adapter = await gpu.requestAdapter();
  if (!adapter) throw fail('WebGPU found no usable GPU adapter.');
  return { device: await adapter.requestDevice(), lost: null };
}

// One device for all surfaces. A failed request or a lost device is forgotten, so the next
// `createBrushworkSurface` asks again.
function acquireDevice() {
  if (shared) return shared;
  const pending = requestDevice().then((gpu) => {
    gpu.device.lost.then((info) => {
      gpu.lost = info;
      if (shared === pending) shared = null;
    });
    return gpu;
  });
  pending.catch(() => {
    if (shared === pending) shared = null;
  });
  shared = pending;
  return pending;
}

// Runs synchronous WebGPU calls inside error scopes. Nothing is awaited between push and pop, so
// surfaces sharing the device never pop each other's scopes. `error` resolves to a GPUError or null.
function scoped(device, work) {
  device.pushErrorScope('out-of-memory');
  device.pushErrorScope('validation');
  let value;
  let popped;
  try {
    value = work();
  } finally {
    popped = Promise.all([device.popErrorScope(), device.popErrorScope()]);
  }
  return { value, error: popped.then(([invalid, memory]) => invalid ?? memory) };
}

async function check(error, what) {
  const found = await error;
  if (found) throw fail(`${what} failed: ${found.message}`, found);
}

async function loadModule(device, url) {
  const response = await fetch(url);
  if (!response.ok) throw fail(`could not fetch ${url} (HTTP ${response.status}).`);
  const code = await response.text();
  const { value: module, error } = scoped(device, () => device.createShaderModule({ label: url, code }));
  const { messages } = await module.getCompilationInfo();
  const errors = messages
    .filter((m) => m.type === 'error')
    .map((m) => `${url}:${m.lineNum}:${m.linePos} ${m.message}`);
  if (errors.length) throw fail(`shader did not compile:\n${errors.join('\n')}`);
  await check(error, `shader ${url}`);
  return module;
}

async function createPipeline(device, label, module, buffers, target) {
  try {
    return await device.createRenderPipelineAsync({
      label,
      layout: 'auto',
      vertex: { module, entryPoint: 'vs_main', buffers },
      fragment: { module, entryPoint: 'fs_main', targets: [target] },
      primitive: { topology: 'triangle-list' },
    });
  } catch (error) {
    throw fail(`${label} pipeline failed: ${error.message}`, error);
  }
}

/**
 * @param {HTMLCanvasElement | OffscreenCanvas} canvas Its `width` and `height` are the pixel space
 *   the engine was stepped in.
 * @param {string} base Absolute path with a trailing slash holding both `.wgsl` files.
 */
export async function createBrushworkSurface(canvas, base) {
  if (typeof base !== 'string' || !base.startsWith('/') || !base.endsWith('/')) {
    throw new TypeError('Brushwork surface: base must be an absolute path ending in "/".');
  }
  if (!canvas.width || !canvas.height) throw fail('the canvas has no size.');

  const gpu = await acquireDevice();
  const { device } = gpu;
  const [strokesModule, presentModule] = await Promise.all([
    loadModule(device, `${base}brushwork_strokes.wgsl`),
    loadModule(device, `${base}brushwork_present.wgsl`),
  ]);
  const format = navigator.gpu.getPreferredCanvasFormat();
  const [strokes, present] = await Promise.all([
    createPipeline(device, 'brushwork strokes', strokesModule, [INSTANCE_LAYOUT], {
      format: STROKES_FORMAT,
      blend: { color: PREMULTIPLIED_OVER, alpha: PREMULTIPLIED_OVER },
    }),
    createPipeline(device, 'brushwork present', presentModule, [], { format }),
  ]);

  const context = canvas.getContext('webgpu');
  if (!context) throw fail('the canvas cannot give a WebGPU context (does it already have another kind?).');

  const frame = new Float32Array(FRAME_FLOATS);
  let frameBuffer;
  let paramsBuffer;
  let instances;
  let sampler;
  let strokesBindings;
  let target; // { texture, view, bindings, width, height }
  let failure = null;
  let disposed = false;

  function createInstances(size) {
    return device.createBuffer({
      label: 'brushwork instances',
      size,
      usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
    });
  }

  function growInstances(needed) {
    const limit = device.limits.maxBufferSize;
    if (needed > limit) throw fail(`${needed} instance bytes exceed this GPU's ${limit}-byte buffer limit.`);
    let size = instances.size;
    while (size < needed) size *= 2;
    const grown = createInstances(Math.min(size, limit));
    instances.destroy();
    instances = grown;
  }

  function resizeTarget() {
    const { width, height } = canvas;
    target?.texture.destroy();
    const texture = device.createTexture({
      label: 'brushwork strokes canvas',
      size: [width, height],
      format: STROKES_FORMAT,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    });
    const view = texture.createView();
    target = { texture, view, width, height, bindings: null };
    target.bindings = device.createBindGroup({
      layout: present.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: frameBuffer } },
        { binding: 1, resource: { buffer: paramsBuffer } },
        { binding: 2, resource: view },
        { binding: 3, resource: sampler },
      ],
    });
  }

  function release() {
    frameBuffer?.destroy();
    paramsBuffer?.destroy();
    instances?.destroy();
    target?.texture.destroy();
    context.unconfigure();
  }

  try {
    const setup = scoped(device, () => {
      context.configure({ device, format, alphaMode: 'opaque' });
      const uniform = GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST;
      frameBuffer = device.createBuffer({ label: 'brushwork frame', size: frame.byteLength, usage: uniform });
      paramsBuffer = device.createBuffer({
        label: 'brushwork params',
        size: PARAMS_FLOATS * Float32Array.BYTES_PER_ELEMENT,
        usage: uniform,
      });
      instances = createInstances(FIRST_INSTANCES * STRIDE);
      sampler = device.createSampler({ magFilter: 'linear', minFilter: 'linear' });
      strokesBindings = device.createBindGroup({
        layout: strokes.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: { buffer: frameBuffer } },
          { binding: 1, resource: { buffer: paramsBuffer } },
        ],
      });
      resizeTarget();
    });
    await check(setup.error, 'setting up GPU resources');
  } catch (error) {
    release();
    throw error;
  }

  function draw(count) {
    const encoder = device.createCommandEncoder({ label: 'brushwork frame' });

    const paint = encoder.beginRenderPass({
      colorAttachments: [{ view: target.view, clearValue: [0, 0, 0, 0], loadOp: 'clear', storeOp: 'store' }],
    });
    if (count > 0) {
      paint.setPipeline(strokes);
      paint.setBindGroup(0, strokesBindings);
      paint.setVertexBuffer(0, instances);
      paint.draw(6, count);
    }
    paint.end();

    const show = encoder.beginRenderPass({
      colorAttachments: [
        {
          view: context.getCurrentTexture().createView(),
          clearValue: [0, 0, 0, 1],
          loadOp: 'clear',
          storeOp: 'store',
        },
      ],
    });
    show.setPipeline(present);
    show.setBindGroup(0, target.bindings);
    show.draw(3);
    show.end();

    device.queue.submit([encoder.finish()]);
  }

  return Object.freeze({
    /**
     * Draws one engine frame. Both arrays are copied before this returns.
     *
     * @param {Uint8Array} bytes `instanceBytes()`: 48 bytes per stroke.
     * @param {Float32Array} params `paramsF32()`: 24 floats.
     */
    paint(bytes, params, timeSeconds, deltaSeconds) {
      if (disposed) throw fail('paint() was called after dispose().');
      if (failure) throw failure;
      if (gpu.lost) {
        throw fail(`the GPU device was lost (${gpu.lost.message || gpu.lost.reason}). Create the surface again.`);
      }
      if (!(bytes instanceof Uint8Array) || bytes.byteLength % STRIDE !== 0) {
        throw new TypeError(`Brushwork surface: bytes must be a Uint8Array of ${STRIDE}-byte instances.`);
      }
      if (!(params instanceof Float32Array) || params.length !== PARAMS_FLOATS) {
        throw new TypeError(`Brushwork surface: params must be a Float32Array of ${PARAMS_FLOATS}.`);
      }
      if (!Number.isFinite(timeSeconds) || !Number.isFinite(deltaSeconds)) {
        throw new TypeError('Brushwork surface: time and delta must be finite seconds.');
      }
      if (!canvas.width || !canvas.height) throw fail('the canvas has no size.');

      const { error } = scoped(device, () => {
        if (canvas.width !== target.width || canvas.height !== target.height) resizeTarget();
        if (bytes.byteLength > instances.size) growInstances(bytes.byteLength);

        frame.set([target.width, target.height, timeSeconds, deltaSeconds]);
        device.queue.writeBuffer(frameBuffer, 0, frame);
        device.queue.writeBuffer(paramsBuffer, 0, params);
        if (bytes.byteLength > 0) device.queue.writeBuffer(instances, 0, bytes);

        draw(bytes.byteLength / STRIDE);
      });
      error.then((found) => {
        if (!found || failure || disposed) return;
        failure = fail(`a frame failed: ${found.message}`, found);
        console.error(failure);
      });
    },

    /** Frees this surface's GPU resources. Safe to call twice; the shared device stays. */
    dispose() {
      if (disposed) return;
      disposed = true;
      release();
    },
  });
}
