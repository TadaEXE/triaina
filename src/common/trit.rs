#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalTrit {
    Negative,
    Zero,
    Positive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionTrit {
    Negative,
    Zero,
    Positive,
    Unknown,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatefulTrit {
    Negative,
    Zero,
    Positive,
    Unknown,
    Error,
    HighZ,
}

impl From<LogicalTrit> for ConnectionTrit {
    fn from(value: LogicalTrit) -> Self {
        match value {
            LogicalTrit::Negative => Self::Negative,
            LogicalTrit::Zero => Self::Zero,
            LogicalTrit::Positive => Self::Positive,
        }
    }
}

impl From<LogicalTrit> for StatefulTrit {
    fn from(value: LogicalTrit) -> Self {
        match value {
            LogicalTrit::Negative => Self::Negative,
            LogicalTrit::Zero => Self::Zero,
            LogicalTrit::Positive => Self::Positive,
        }
    }
}

impl From<ConnectionTrit> for StatefulTrit {
    fn from(value: ConnectionTrit) -> Self {
        match value {
            ConnectionTrit::Negative => Self::Negative,
            ConnectionTrit::Zero => Self::Zero,
            ConnectionTrit::Positive => Self::Positive,
            ConnectionTrit::Unknown => Self::Unknown,
            ConnectionTrit::Error => Self::Error,
        }
    }
}

impl TryFrom<ConnectionTrit> for LogicalTrit {
    type Error = ();

    fn try_from(value: ConnectionTrit) -> Result<Self, Self::Error> {
        match value {
            ConnectionTrit::Negative => Ok(Self::Negative),
            ConnectionTrit::Zero => Ok(Self::Zero),
            ConnectionTrit::Positive => Ok(Self::Positive),
            _ => Err(()),
        }
    }
}

impl TryFrom<StatefulTrit> for LogicalTrit {
    type Error = ();

    fn try_from(value: StatefulTrit) -> Result<Self, Self::Error> {
        match value {
            StatefulTrit::Negative => Ok(Self::Negative),
            StatefulTrit::Zero => Ok(Self::Zero),
            StatefulTrit::Positive => Ok(Self::Positive),
            _ => Err(()),
        }
    }
}

impl TryFrom<StatefulTrit> for ConnectionTrit {
    type Error = ();

    fn try_from(
        value: StatefulTrit,
    ) -> Result<Self, <ConnectionTrit as TryFrom<StatefulTrit>>::Error> {
        match value {
            StatefulTrit::Negative => Ok(Self::Negative),
            StatefulTrit::Zero => Ok(Self::Zero),
            StatefulTrit::Positive => Ok(Self::Positive),
            StatefulTrit::Unknown => Ok(Self::Unknown),
            StatefulTrit::Error => Ok(Self::Error),
            StatefulTrit::HighZ => Err(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TritVector {
    pub trits: Vec<StatefulTrit>,
}

impl StatefulTrit {
    pub fn from_symbol(c: char) -> Option<Self> {
        Some(match c {
            '-' => Self::Negative,
            '0' => Self::Zero,
            '+' => Self::Positive,
            'u' => Self::Unknown,
            'z' => Self::HighZ,
            'e' => Self::Error,
            _ => return None,
        })
    }

    pub fn symbol(self) -> char {
        match self {
            Self::Negative => '-',
            Self::Zero => '0',
            Self::Positive => '+',
            Self::Unknown => 'u',
            Self::HighZ => 'z',
            Self::Error => 'e',
        }
    }
}
