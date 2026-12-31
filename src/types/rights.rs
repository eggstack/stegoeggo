use serde::{Deserialize, Serialize};

/// IPTC Data Mining tag values; `Unspecified` emits no `plus:DataMining` property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[non_exhaustive]
pub enum DmiValue {
    /// No DMI restriction specified (default).
    #[default]
    Unspecified,
    /// Content may be used for AI/ML training.
    Allowed,
    /// Prohibited for AI/ML training.
    ProhibitedAiMlTraining,
    /// Prohibited for generative AI training.
    ProhibitedGenAiMlTraining,
    /// Prohibited except for search engine indexing.
    ProhibitedExceptSearchEngineIndexing,
    /// All uses prohibited.
    Prohibited,
    /// Prohibited, see constraints for details.
    ProhibitedSeeConstraints,
}

impl DmiValue {
    /// Returns the string representation of this DMI value.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            DmiValue::Unspecified => "Unspecified",
            DmiValue::Allowed => "Allowed",
            DmiValue::ProhibitedAiMlTraining => "ProhibitedAiMlTraining",
            DmiValue::ProhibitedGenAiMlTraining => "ProhibitedGenAiMlTraining",
            DmiValue::ProhibitedExceptSearchEngineIndexing => {
                "ProhibitedExceptSearchEngineIndexing"
            }
            DmiValue::Prohibited => "Prohibited",
            DmiValue::ProhibitedSeeConstraints => "ProhibitedSeeConstraints",
        }
    }

    /// Returns the IPTC XMP property name for this DMI value.
    pub fn to_iptc_property(&self) -> &'static str {
        match self {
            DmiValue::Unspecified => "Iptc4xmpExt:DMI",
            DmiValue::Allowed => "Iptc4xmpExt:DMI-Allowed",
            DmiValue::ProhibitedAiMlTraining => "Iptc4xmpExt:DMI-Prohibited",
            DmiValue::ProhibitedGenAiMlTraining => "Iptc4xmpExt:DMI-Prohibited",
            DmiValue::ProhibitedExceptSearchEngineIndexing => "Iptc4xmpExt:DMI-Prohibited",
            DmiValue::Prohibited => "Iptc4xmpExt:DMI-Prohibited",
            DmiValue::ProhibitedSeeConstraints => "Iptc4xmpExt:DMI-Prohibited",
        }
    }

    /// Returns the bare PLUS controlled-vocabulary key for this DMI value.
    #[must_use]
    pub fn plus_vocab_key(self) -> &'static str {
        match self {
            DmiValue::Unspecified => "DMI-UNSPECIFIED",
            DmiValue::Allowed => "DMI-ALLOWED",
            DmiValue::ProhibitedAiMlTraining => "DMI-PROHIBITED-AIMLTRAINING",
            DmiValue::ProhibitedGenAiMlTraining => "DMI-PROHIBITED-GENAIMLTRAINING",
            DmiValue::ProhibitedExceptSearchEngineIndexing => {
                "DMI-PROHIBITED-EXCEPTSEARCHENGINEINDEXING"
            }
            DmiValue::Prohibited => "DMI-PROHIBITED",
            DmiValue::ProhibitedSeeConstraints => "DMI-PROHIBITED-SEECONSTRAINT",
        }
    }

    /// Returns the full PLUS URI for this DMI value, or `None` for `Unspecified`.
    #[must_use]
    pub fn plus_vocab_uri(self) -> Option<&'static str> {
        match self {
            DmiValue::Unspecified => None,
            DmiValue::Allowed => Some("http://ns.useplus.org/ldf/vocab/DMI-ALLOWED"),
            DmiValue::ProhibitedAiMlTraining => {
                Some("http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-AIMLTRAINING")
            }
            DmiValue::ProhibitedGenAiMlTraining => {
                Some("http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-GENAIMLTRAINING")
            }
            DmiValue::ProhibitedExceptSearchEngineIndexing => {
                Some("http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-EXCEPTSEARCHENGINEINDEXING")
            }
            DmiValue::Prohibited => Some("http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED"),
            DmiValue::ProhibitedSeeConstraints => {
                Some("http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-SEECONSTRAINT")
            }
        }
    }

    /// Parse a full canonical PLUS vocabulary URI into a `DmiValue`.
    #[must_use]
    pub fn from_plus_vocab_uri(value: &str) -> Option<Self> {
        let key = value.strip_prefix(PLUS_VOCAB_PREFIX)?;
        if key.is_empty()
            || key.contains('/')
            || key.contains('?')
            || key.contains('#')
            || key.chars().any(|c| c.is_whitespace())
        {
            return None;
        }
        Self::from_plus_vocab_key_only(key)
    }

    /// Parse a bare PLUS vocabulary key into a `DmiValue`.
    #[must_use]
    pub fn from_plus_vocab_key(key: &str) -> Option<Self> {
        if key.contains('/') || key.contains(':') || key.contains('?') || key.contains('#') {
            return None;
        }
        let trimmed = key.trim();
        if trimmed != key {
            return None;
        }
        Self::from_plus_vocab_key_only(key)
    }

    fn from_plus_vocab_key_only(key: &str) -> Option<Self> {
        match key {
            "DMI-UNSPECIFIED" => Some(DmiValue::Unspecified),
            "DMI-ALLOWED" => Some(DmiValue::Allowed),
            "DMI-PROHIBITED-AIMLTRAINING" => Some(DmiValue::ProhibitedAiMlTraining),
            "DMI-PROHIBITED-GENAIMLTRAINING" => Some(DmiValue::ProhibitedGenAiMlTraining),
            "DMI-PROHIBITED-EXCEPTSEARCHENGINEINDEXING" => {
                Some(DmiValue::ProhibitedExceptSearchEngineIndexing)
            }
            "DMI-PROHIBITED" => Some(DmiValue::Prohibited),
            "DMI-PROHIBITED-SEECONSTRAINT" => Some(DmiValue::ProhibitedSeeConstraints),
            _ => None,
        }
    }
}

/// PLUS LDF namespace URI for the `plus` prefix.
pub const PLUS_NAMESPACE: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
/// PLUS Data Mining property name (without prefix).
pub const PLUS_DATA_MINING_PROPERTY: &str = "plus:DataMining";
/// PLUS controlled-vocabulary URI prefix for Data Mining values.
pub const PLUS_VOCAB_PREFIX: &str = "http://ns.useplus.org/ldf/vocab/";
