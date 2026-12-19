#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalType {
    Scalar,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Signal {
    Scalar(f64),
}

impl Signal {
    pub fn signal_type(&self) -> SignalType {
        match self {
            Signal::Scalar(_) => SignalType::Scalar,
        }
    }
}
