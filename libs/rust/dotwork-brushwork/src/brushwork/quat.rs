//! Pure-Rust unit quaternion SLERP for 3D `turn` rotation matrix interpolation.
//!
//! Replaces element-wise matrix `mix(ta, tb, blend)` which shrinks and shears tilted layers
//! halfway through large rotations. Guarantees `det(R) == +1` and unit orthogonal axes at every `t`.

/// Unit quaternion `[w, x, y, z]`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Quat {
    pub(super) w: f32,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
}

impl Quat {
    fn normalize(self) -> Self {
        let len = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if len > 1e-7 && len.is_finite() {
            Self {
                w: self.w / len,
                x: self.x / len,
                y: self.y / len,
                z: self.z / len,
            }
        } else {
            Self {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }
        }
    }
}

/// Converts a row-major 3x3 orthogonal rotation matrix `[m00, m01, m02, m10, m11, m12, m20, m21, m22]`
/// into a unit quaternion (Shepperd's numerically stable branch selection).
pub(super) fn mat3_to_quat(m: [f32; 9]) -> Quat {
    let trace = m[0] + m[4] + m[8];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quat {
            w: 0.25 * s,
            x: (m[7] - m[5]) / s,
            y: (m[2] - m[6]) / s,
            z: (m[3] - m[1]) / s,
        }
    } else if m[0] > m[4] && m[0] > m[8] {
        let s = (1.0 + m[0] - m[4] - m[8]).max(1e-12).sqrt() * 2.0;
        Quat {
            w: (m[7] - m[5]) / s,
            x: 0.25 * s,
            y: (m[1] + m[3]) / s,
            z: (m[2] + m[6]) / s,
        }
    } else if m[4] > m[8] {
        let s = (1.0 + m[4] - m[0] - m[8]).max(1e-12).sqrt() * 2.0;
        Quat {
            w: (m[2] - m[6]) / s,
            x: (m[1] + m[3]) / s,
            y: 0.25 * s,
            z: (m[5] + m[7]) / s,
        }
    } else {
        let s = (1.0 + m[8] - m[0] - m[4]).max(1e-12).sqrt() * 2.0;
        Quat {
            w: (m[3] - m[1]) / s,
            x: (m[2] + m[6]) / s,
            y: (m[5] + m[7]) / s,
            z: 0.25 * s,
        }
    };
    q.normalize()
}

/// Converts a unit quaternion back to a row-major 3x3 rotation matrix.
pub(super) fn quat_to_mat3(q: Quat) -> [f32; 9] {
    let q = q.normalize();
    let (w, x, y, z) = (q.w, q.x, q.y, q.z);
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);
    [
        1.0 - 2.0 * (yy + zz),
        2.0 * (xy - wz),
        2.0 * (xz + wy),
        2.0 * (xy + wz),
        1.0 - 2.0 * (xx + zz),
        2.0 * (yz - wx),
        2.0 * (xz - wy),
        2.0 * (yz + wx),
        1.0 - 2.0 * (xx + yy),
    ]
}

/// Shortest-arc spherical linear interpolation between two 3x3 rotation matrices.
pub(super) fn slerp_mat3(a: [f32; 9], b: [f32; 9], t: f32) -> [f32; 9] {
    let t = t.clamp(0.0, 1.0);
    if t <= 1e-6 {
        return a;
    }
    if t >= 1.0 - 1e-6 {
        return b;
    }
    let qa = mat3_to_quat(a);
    let mut qb = mat3_to_quat(b);
    let mut dot = qa.w * qb.w + qa.x * qb.x + qa.y * qb.y + qa.z * qb.z;
    if dot < 0.0 {
        dot = -dot;
        qb = Quat {
            w: -qb.w,
            x: -qb.x,
            y: -qb.y,
            z: -qb.z,
        };
    }
    let q = if dot > 0.9995 {
        Quat {
            w: qa.w + (qb.w - qa.w) * t,
            x: qa.x + (qb.x - qa.x) * t,
            y: qa.y + (qb.y - qa.y) * t,
            z: qa.z + (qb.z - qa.z) * t,
        }
        .normalize()
    } else {
        let theta = dot.clamp(-1.0, 1.0).acos();
        let sin_theta = theta.sin().max(1e-7);
        let w0 = ((1.0 - t) * theta).sin() / sin_theta;
        let w1 = (t * theta).sin() / sin_theta;
        Quat {
            w: qa.w * w0 + qb.w * w1,
            x: qa.x * w0 + qb.x * w1,
            y: qa.y * w0 + qb.y * w1,
            z: qa.z * w0 + qb.z * w1,
        }
        .normalize()
    };
    quat_to_mat3(q)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn rot_y(angle: f32) -> [f32; 9] {
        let (s, c) = angle.sin_cos();
        [c, 0.0, s, 0.0, 1.0, 0.0, -s, 0.0, c]
    }

    fn det3(m: [f32; 9]) -> f32 {
        m[0] * (m[4] * m[8] - m[5] * m[7])
            - m[1] * (m[3] * m[8] - m[5] * m[6])
            + m[2] * (m[3] * m[7] - m[4] * m[6])
    }

    #[test]
    fn slerp_preserves_rigid_orthonormality_at_midpoint_of_180_degree_turn() {
        let a = rot_y(0.0);
        let b = rot_y(PI * 0.99);
        let mid = slerp_mat3(a, b, 0.5);
        assert!((det3(mid) - 1.0).abs() < 1e-4, "det={}", det3(mid));
        // Column 0 must stay unit length (element-wise mix would collapse near 0!).
        let col0_len = (mid[0] * mid[0] + mid[3] * mid[3] + mid[6] * mid[6]).sqrt();
        assert!((col0_len - 1.0).abs() < 1e-4, "col0_len={col0_len}");
    }
}
