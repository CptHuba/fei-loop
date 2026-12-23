use crate::math::{Quaternion, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalType {
    Scalar,
    Vec3,
    Quaternion,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Signal {
    Scalar(f64),
    Vec3(Vec3),
    Quaternion(Quaternion),
}

impl Signal {
    /// False for infinite or NaN values, which mean the simulation has diverged.
    pub fn is_finite(&self) -> bool {
        match self {
            Signal::Scalar(value) => value.is_finite(),
            Signal::Vec3(value) => value.is_finite(),
            Signal::Quaternion(value) => value.is_finite(),
        }
    }

    /// The value of a `Scalar` signal.
    ///
    /// Panics for any other type. Ports declare their types, so a mismatch here is a bug in
    /// the program and not something a graph should be able to cause.
    #[track_caller]
    pub fn scalar(&self) -> f64 {
        match self {
            Signal::Scalar(value) => *value,
            other => panic!("expected a Scalar signal, got {:?}", other.signal_type()),
        }
    }

    /// The value of a `Vec3` signal. Panics for any other type, like `scalar`.
    #[track_caller]
    pub fn vec3(&self) -> Vec3 {
        match self {
            Signal::Vec3(value) => *value,
            other => panic!("expected a Vec3 signal, got {:?}", other.signal_type()),
        }
    }

    /// The value of a `Quaternion` signal. Panics for any other type, like `scalar`.
    #[track_caller]
    pub fn quaternion(&self) -> Quaternion {
        match self {
            Signal::Quaternion(value) => *value,
            other => panic!(
                "expected a Quaternion signal, got {:?}",
                other.signal_type()
            ),
        }
    }

    pub fn signal_type(&self) -> SignalType {
        match self {
            Signal::Scalar(_) => SignalType::Scalar,
            Signal::Vec3(_) => SignalType::Vec3,
            Signal::Quaternion(_) => SignalType::Quaternion,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_returns_the_value() {
        assert_eq!(Signal::Scalar(1.5).scalar(), 1.5);
    }

    #[test]
    #[should_panic(expected = "expected a Scalar signal, got Vec3")]
    fn scalar_refuses_another_type() {
        Signal::Vec3(Vec3::ZERO).scalar();
    }

    #[test]
    fn vec3_returns_the_value() {
        let value = Vec3 {
            x: 1.0,
            y: -2.0,
            z: 3.0,
        };

        assert_eq!(Signal::Vec3(value).vec3(), value);
    }

    #[test]
    #[should_panic(expected = "expected a Vec3 signal, got Scalar")]
    fn vec3_refuses_another_type() {
        Signal::Scalar(1.0).vec3();
    }

    #[test]
    fn quaternion_returns_the_value() {
        let value = Quaternion::new(1.0, 2.0, 3.0, 4.0).unwrap();

        assert_eq!(Signal::Quaternion(value).quaternion(), value);
    }

    #[test]
    #[should_panic(expected = "expected a Quaternion signal, got Scalar")]
    fn quaternion_refuses_another_type() {
        Signal::Scalar(1.0).quaternion();
    }

    #[test]
    fn signal_type_matches_the_value() {
        assert_eq!(Signal::Scalar(0.0).signal_type(), SignalType::Scalar);
        assert_eq!(Signal::Vec3(Vec3::ZERO).signal_type(), SignalType::Vec3);
        assert_eq!(
            Signal::Quaternion(Quaternion::IDENTITY).signal_type(),
            SignalType::Quaternion
        );
    }

    #[test]
    fn a_non_finite_component_makes_the_signal_not_finite() {
        let bad = Vec3 {
            x: 0.0,
            y: f64::NAN,
            z: 0.0,
        };

        assert!(Signal::Vec3(Vec3::ZERO).is_finite());
        assert!(!Signal::Vec3(bad).is_finite());
        assert!(!Signal::Scalar(f64::INFINITY).is_finite());
        assert!(Signal::Quaternion(Quaternion::IDENTITY).is_finite());
    }
}
