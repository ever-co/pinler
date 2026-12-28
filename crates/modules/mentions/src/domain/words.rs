// SPDX-License-Identifier: Apache-2.0
//! Closed lists of values that the tables, the answers and the questions write as the same word.

/// Makes a list of values, each with its word: `ALL` in the order of the list, `as_str`, `parse`, and the same word in
/// JSON, in the API document and in the database.
macro_rules! word_list {
    (
        $(#[$about:meta])*
        $visible:vis enum $name:ident {
            $( $(#[$says:meta])* $value:ident = $word:tt, )+
        }
    ) => {
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
            serde::Serialize, serde::Deserialize,
            sea_orm::EnumIter, sea_orm::DeriveActiveEnum, utoipa::ToSchema,
        )]
        #[sea_orm(rs_type = "String", db_type = "Text")]
        $(#[$about])*
        $visible enum $name {
            $(
                $(#[$says])*
                #[serde(rename = $word)]
                #[sea_orm(string_value = $word)]
                $value,
            )+
        }

        #[allow(dead_code, reason = "every list has the three, and not every list is asked for each")]
        impl $name {
            /// Every value, in the order of the old list.
            $visible const ALL: &'static [Self] = &[$( Self::$value ),+];

            /// The word of the value.
            $visible const fn as_str(self) -> &'static str {
                match self {
                    $( Self::$value => $word, )+
                }
            }

            /// The value of a word.
            $visible fn parse(word: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.as_str() == word)
            }
        }
    };
}

pub(crate) use word_list;
