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

    pub fn component_mul(self, other: Self) -> Self {
        Self {
            x: self.x * other.x,
            y: self.y * other.y,
            z: self.z * other.z,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn component_mul_multiplies_matching_components() {
        assert_eq!(A.component_mul(B), vec3(4.0, -10.0, -21.0));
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
}
