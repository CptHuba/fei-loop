#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalType {
    Scalar,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Signal {
    Scalar(f64),
}

impl Signal {
    /// False for infinite or NaN values, which mean the simulation has diverged.
    pub fn is_finite(&self) -> bool {
        match self {
            Signal::Scalar(value) => value.is_finite(),
        }
    }

    pub fn signal_type(&self) -> SignalType {
        match self {
            Signal::Scalar(_) => SignalType::Scalar,
        }
    }
}
