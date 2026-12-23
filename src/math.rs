use std::ops::{Add, AddAssign, Mul, Neg, Sub};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn component_mul(self, other: Self) -> Self {
        Self {
            x: self.x * other.x,
            y: self.y * other.y,
            z: self.z * other.z,
        }
    }

    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }
}

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, other: Self) {
        self.x += other.x;
        self.y += other.y;
        self.z += other.z;
    }
}

impl Mul<f64> for Vec3 {
    type Output = Self;

    fn mul(self, scalar: f64) -> Self {
        Self {
            x: self.x * scalar,
            y: self.y * scalar,
            z: self.z * scalar,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quaternion {
    w: f64,
    x: f64,
    y: f64,
    z: f64,
}

impl Quaternion {
    pub const IDENTITY: Self = Self {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub fn new(w: f64, x: f64, y: f64, z: f64) -> Option<Self> {
        let q = Self { w, x, y, z };

        if !q.is_finite() {
            return None;
        }

        let len_sq = q.length_squared();

        if len_sq <= 1e-12 {
            return None;
        }

        Some(q.normalized())
    }

    pub fn is_finite(self) -> bool {
        self.w.is_finite() && self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    fn length_squared(self) -> f64 {
        self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z
    }

    fn normalized(self) -> Self {
        let inv_len = 1.0 / self.length_squared().sqrt();

        Self {
            w: self.w * inv_len,
            x: self.x * inv_len,
            y: self.y * inv_len,
            z: self.z * inv_len,
        }
    }

    pub fn conjugate(self) -> Self {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    /// Rotates a vector from body coordinates to world coordinates.
    pub fn rotate_vec(self, v: Vec3) -> Vec3 {
        let qv = Vec3 {
            x: self.x,
            y: self.y,
            z: self.z,
        };

        let t = qv.cross(v) * 2.0;

        v + t * self.w + qv.cross(t)
    }

    /// The attitude after turning at `body_rates` (rad/s, about the body axes) for `dt`
    /// seconds. Exact as long as the rates are constant during the step.
    ///
    /// Non-finite rates give a non-finite attitude.
    pub fn integrate_body_rates(self, body_rates: Vec3, dt: f64) -> Self {
        let rate = body_rates.length();
        // Without a rotation there is no axis to divide out.
        if rate == 0.0 {
            return self;
        }

        let half_angle = rate * dt * 0.5;
        let axis = body_rates * (1.0 / rate);
        let v = axis * half_angle.sin();
        let delta = Self {
            w: half_angle.cos(),
            x: v.x,
            y: v.y,
            z: v.z,
        };

        // The body axes are on the right of the product. Normalizing removes rounding drift.
        (self * delta).normalized()
    }
}

/// Hamilton product. `a * b` applies `b` first, then `a`.
impl Mul for Quaternion {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self {
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,

            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,

            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,

            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    const X: Vec3 = vec3(1.0, 0.0, 0.0);
    const Y: Vec3 = vec3(0.0, 1.0, 0.0);
    const Z: Vec3 = vec3(0.0, 0.0, 1.0);

    // All components differ, so mixing up two of them changes the result.
    const A: Vec3 = vec3(1.0, -2.0, 3.0);
    const B: Vec3 = vec3(4.0, 5.0, -7.0);

    const fn vec3(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3 { x, y, z }
    }

    #[test]
    fn cross_of_two_axes_gives_the_third() {
        assert_eq!(X.cross(Y), Z);
        assert_eq!(Y.cross(Z), X);
        assert_eq!(Z.cross(X), Y);
    }

    #[test]
    fn cross_matches_a_hand_computed_result() {
        assert_eq!(A.cross(B), vec3(-1.0, 19.0, 13.0));
    }

    /// Exact even with rounding, because both sides subtract the same two products and only
    /// the order differs.
    #[test]
    fn swapping_the_operands_negates_cross() {
        let a = vec3(0.1, -0.2, 0.3);
        let b = vec3(0.7, 1.1, -1.3);

        assert_eq!(a.cross(b), -b.cross(a));
    }

    #[test]
    fn cross_with_itself_is_zero() {
        let a = vec3(0.1, -0.2, 0.3);

        assert_eq!(a.cross(a), Vec3::ZERO);
    }

    #[test]
    fn dot_adds_the_products_of_all_components() {
        assert_eq!(A.dot(B), -27.0);
    }

    #[test]
    fn component_mul_multiplies_matching_components() {
        assert_eq!(A.component_mul(B), vec3(4.0, -10.0, -21.0));
    }

    #[test]
    fn length_uses_every_component() {
        assert_eq!(vec3(2.0, -3.0, 6.0).length(), 7.0);
    }

    #[test]
    fn operators_apply_to_every_component() {
        assert_eq!(A + B, vec3(5.0, 3.0, -4.0));
        assert_eq!(A - B, vec3(-3.0, -7.0, 10.0));
        assert_eq!(-A, vec3(-1.0, 2.0, -3.0));
        assert_eq!(A * 2.0, vec3(2.0, -4.0, 6.0));
    }

    #[test]
    fn add_assign_matches_add() {
        let mut sum = A;
        sum += B;

        assert_eq!(sum, A + B);
    }

    #[test]
    fn one_bad_component_makes_the_vector_not_finite() {
        assert!(A.is_finite());

        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!vec3(bad, 0.0, 0.0).is_finite());
            assert!(!vec3(0.0, bad, 0.0).is_finite());
            assert!(!vec3(0.0, 0.0, bad).is_finite());
        }
    }

    const TOLERANCE: f64 = 1e-9;

    fn assert_close(actual: Vec3, expected: Vec3) {
        let error = actual - expected;
        assert!(
            error.x.abs() < TOLERANCE && error.y.abs() < TOLERANCE && error.z.abs() < TOLERANCE,
            "expected {expected:?}, got {actual:?}"
        );
    }

    /// A rotation by `angle` radians about the unit vector `axis`.
    fn rotation(axis: Vec3, angle: f64) -> Quaternion {
        let v = axis * (angle / 2.0).sin();
        Quaternion::new((angle / 2.0).cos(), v.x, v.y, v.z).unwrap()
    }

    #[test]
    fn new_normalizes_its_components() {
        assert_eq!(
            Quaternion::new(2.0, 0.0, 0.0, 0.0),
            Some(Quaternion::IDENTITY)
        );
    }

    #[test]
    fn new_refuses_components_without_a_direction() {
        assert_eq!(Quaternion::new(0.0, 0.0, 0.0, 0.0), None);
        assert_eq!(Quaternion::new(f64::NAN, 0.0, 0.0, 0.0), None);
        assert_eq!(Quaternion::new(1.0, 0.0, f64::INFINITY, 0.0), None);
    }

    #[test]
    fn identity_leaves_a_vector_unchanged() {
        assert_eq!(Quaternion::IDENTITY.rotate_vec(A), A);
    }

    #[test]
    fn quarter_turns_follow_the_right_hand_rule() {
        assert_close(rotation(X, FRAC_PI_2).rotate_vec(Z), -Y);
        assert_close(rotation(Y, FRAC_PI_2).rotate_vec(X), -Z);
        assert_close(rotation(Z, FRAC_PI_2).rotate_vec(X), Y);
    }

    #[test]
    fn product_applies_the_right_rotation_first() {
        let a = rotation(Z, 0.7);
        let b = rotation(X, -1.2);

        assert_close((a * b).rotate_vec(A), a.rotate_vec(b.rotate_vec(A)));
    }

    #[test]
    fn conjugate_undoes_the_rotation() {
        let q = rotation(Z, 0.7) * rotation(X, -1.2);

        assert_close(q.conjugate().rotate_vec(q.rotate_vec(A)), A);
    }

    /// Exact for a constant rate, so the size of the step must not matter.
    #[test]
    fn constant_rate_turns_by_rate_times_time() {
        let rates = vec3(0.3, -0.4, 1.2);
        let length = 1.3;
        let expected = rotation(rates * (1.0 / length), length).rotate_vec(A);

        for steps in [1, 10, 1000] {
            let dt = 1.0 / steps as f64;
            let mut q = Quaternion::IDENTITY;
            for _ in 0..steps {
                q = q.integrate_body_rates(rates, dt);
            }
            assert_close(q.rotate_vec(A), expected);
        }
    }

    /// After a quarter yaw the body's x axis points along world y, so a roll turns about
    /// world y. Treating the rates as world rates would turn about world x instead.
    #[test]
    fn rates_are_about_the_body_axes() {
        let yawed = rotation(Z, FRAC_PI_2);
        let rolled = yawed.integrate_body_rates(X * FRAC_PI_2, 1.0);

        assert_close(rolled.rotate_vec(Z), X);
    }

    #[test]
    fn zero_rate_keeps_the_attitude() {
        let q = rotation(Z, 0.7);

        assert_eq!(q.integrate_body_rates(Vec3::ZERO, 0.001), q);
    }

    #[test]
    fn many_steps_keep_the_length_at_one() {
        let mut q = Quaternion::IDENTITY;
        for _ in 0..100_000 {
            q = q.integrate_body_rates(A, 0.001);
        }

        assert!((q.length_squared() - 1.0).abs() < 1e-12);
    }

    /// The live driver detects divergence by looking for non-finite values, so they have to
    /// get through without a panic.
    #[test]
    fn diverged_rates_give_a_non_finite_attitude() {
        for rate in [f64::NAN, f64::INFINITY, 1e200] {
            let q = Quaternion::IDENTITY.integrate_body_rates(X * rate, 0.001);

            assert!(!q.is_finite());
        }
    }
}
