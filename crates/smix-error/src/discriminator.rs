use serde::{Deserialize, Serialize};

/// Newtype around `false` — used as the structured failure’s `ok`
/// discriminator. Serializes/deserializes as the JSON literal `false`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct False(pub bool);
