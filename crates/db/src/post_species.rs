use crate::SpeciesId;
use serde::Deserialize;
use serde::Serialize;

/// Marks a post which never gets a species. It cannot be a latin name.
const NOT_APPLICABLE: &str = "-";

/// The species shown on a post.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum PostSpecies {
    /// Not assigned yet.
    #[default]
    Unset,
    /// There is nothing to assign, for instance on a landscape.
    NotApplicable,
    Known(SpeciesId),
}

impl PostSpecies {
    pub const fn id(&self) -> Option<&SpeciesId> {
        match self {
            Self::Known(id) => Some(id),
            Self::Unset | Self::NotApplicable => None,
        }
    }

    pub const fn is_unset(&self) -> bool {
        matches!(self, Self::Unset)
    }
}

impl From<PostSpecies> for String {
    fn from(val: PostSpecies) -> Self {
        match val {
            PostSpecies::Unset => String::new(),
            PostSpecies::NotApplicable => NOT_APPLICABLE.to_owned(),
            PostSpecies::Known(id) => id.into(),
        }
    }
}

impl TryFrom<String> for PostSpecies {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "" => Ok(Self::Unset),
            NOT_APPLICABLE => Ok(Self::NotApplicable),
            _ => SpeciesId::try_from(value).map(Self::Known),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Post;

    fn species_line(species: PostSpecies) -> Option<String> {
        let post = Post {
            species,
            ..Post::default()
        };
        let text = toml::to_string(&post).unwrap();
        let read: Post = toml::from_str(&text).unwrap();
        assert_eq!(read.species, post.species);

        text.lines()
            .find(|line| line.starts_with("species ="))
            .map(str::to_owned)
    }

    #[test]
    fn is_stored_as_optional_string() {
        let id = SpeciesId::try_from("Aus bus".to_owned()).unwrap();

        assert_eq!(species_line(PostSpecies::Unset), None);
        assert_eq!(
            species_line(PostSpecies::NotApplicable).as_deref(),
            Some(r#"species = "-""#)
        );
        assert_eq!(
            species_line(PostSpecies::Known(id)).as_deref(),
            Some(r#"species = "Aus bus""#)
        );
    }
}
