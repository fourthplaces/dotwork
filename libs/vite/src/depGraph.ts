import path from 'node:path';

/**
 * Compiler-resolved per-ref `.pc` dependency graph (Contract 5.2, Gate A22).
 *
 * Keyed strictly by `(resolvedRef, pcRel)` so the same `.pc` path across two different Takes
 * (or `main` vs a draft Take) maintains completely independent transitive import closures.
 * Uses server `/draft/compile-pc` compiler-resolved `dependencies: string[]` whenever available,
 * falling back to source import scanning only for legacy daemons that omit `dependencies`.
 */
export class PcDepGraph {
  private readonly edgesByRef = new Map<string, Map<string, Set<string>>>();

  private refMap(resolvedRef: string): Map<string, Set<string>> {
    const key = resolvedRef.trim() || 'main';
    let map = this.edgesByRef.get(key);
    if (!map) {
      map = new Map<string, Set<string>>();
      this.edgesByRef.set(key, map);
    }
    return map;
  }

  /**
   * Record dependencies for `(resolvedRef, pcRel)`.
   * Prefers compiler-resolved `compilerDeps` from Paperclip `PcGraph`; falls back to import regex
   * only when `compilerDeps` is undefined (legacy daemon compatibility).
   */
  record(
    resolvedRef: string,
    pcRel: string,
    compilerDeps?: ReadonlyArray<string>,
    fallbackSourceText?: string,
  ): void {
    const deps = new Set<string>();
    if (Array.isArray(compilerDeps)) {
      for (const raw of compilerDeps) {
        const clean = raw.trim().replace(/^\/+/, '').replace(/\\/g, '/');
        if (clean && clean !== pcRel) {
          deps.add(clean);
        }
      }
    } else if (typeof fallbackSourceText === 'string' && fallbackSourceText.length > 0) {
      const re = /import\s+["']([^"']+\.pc(?:\.css)?)["']/g;
      const baseDir = path.posix.dirname(pcRel);
      let m: RegExpExecArray | null;
      while ((m = re.exec(fallbackSourceText)) !== null) {
        let spec = m[1]!;
        if (spec.endsWith('.pc.css')) spec = spec.slice(0, -4);
        if (spec.startsWith('.')) {
          const joined = path.posix.normalize(path.posix.join(baseDir, spec));
          if (joined && joined !== pcRel && !joined.startsWith('..')) {
            deps.add(joined);
          }
        }
      }
    }
    this.refMap(resolvedRef).set(pcRel, deps);
  }

  /** Expand transitive `.pc` dependents strictly within `resolvedRef`'s dependency graph (Gate A22). */
  expandTransitiveDependents(resolvedRef: string, initialRels: ReadonlySet<string>): Set<string> {
    const expanded = new Set(initialRels);
    const refEdges = this.edgesByRef.get(resolvedRef.trim() || 'main');
    if (!refEdges || refEdges.size === 0) return expanded;

    let added = true;
    while (added) {
      added = false;
      for (const [importerRel, deps] of refEdges.entries()) {
        if (expanded.has(importerRel)) continue;
        for (const dep of deps) {
          if (expanded.has(dep)) {
            expanded.add(importerRel);
            added = true;
            break;
          }
        }
      }
    }
    return expanded;
  }

  clearRef(resolvedRef: string): void {
    this.edgesByRef.delete(resolvedRef.trim() || 'main');
  }
}
