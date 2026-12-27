pub trait Choice: Copy + Eq + 'static {
    /// A select control shows the values in this order.
    const ALL: &'static [Self];

    /// The text that identifies the value in the settings file.
    fn id(self) -> &'static str;

    fn label(self) -> &'static str;

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|choice| choice.id() == id)
    }
}

macro_rules! choices {
    (
        $(#[$enum_attribute:meta])*
        pub enum $name:ident {
            $(
                $(#[$variant_attribute:meta])*
                $variant:ident = $id:literal $(=> $label:literal)?,
            )+
        }
    ) => {
        $(#[$enum_attribute])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $($(#[$variant_attribute])* $variant,)+
        }

        impl $crate::Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$variant,)+];

            fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => $id,)+
                }
            }

            fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $crate::choice::choices!(@label $id $($label)?),)+
                }
            }
        }
    };
    (@label $id:literal) => { $id };
    (@label $id:literal $label:literal) => { $label };
}

pub(crate) use choices;
