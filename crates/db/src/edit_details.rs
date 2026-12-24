use crate::Database;
use crate::Post;
use crate::PostId;
use crate::PostSpecies;
use crate::PostState;
use crate::TagList;
use crate::Transaction;
use crate::post::PublishedState;

#[derive(Clone, Debug)]
pub enum EditDetails {
    SetPublished(PostId, PublishedState),
    Example(PostId, bool),
    SetPolish(PostId, String),
    SetEnglish(PostId, String),
    SetTags(PostId, TagList),
    SetSpecies(PostId, PostSpecies),
    SetSocialMediaLink(PostId, String, SocialMediaLink),
    ToggleLabel(PostId, String),
}

#[derive(Clone, Debug)]
pub enum SocialMediaLink {
    Facebook,
    Instagram,
}

impl EditDetails {
    const fn id(&self) -> PostId {
        match self {
            Self::SetPublished(id, _)
            | Self::Example(id, _)
            | Self::SetPolish(id, _)
            | Self::SetEnglish(id, _)
            | Self::SetTags(id, _)
            | Self::SetSpecies(id, _)
            | Self::SetSocialMediaLink(id, _, _)
            | Self::ToggleLabel(id, _) => *id,
        }
    }
}

/// Applies changes of a single post made by one user action.
///
/// They are undone together.
pub fn apply(mut actions: Vec<EditDetails>, db: &mut Database) {
    let Some(id) = actions.first().map(EditDetails::id) else {
        return;
    };

    // A post without species cannot be an example of one.
    if actions
        .iter()
        .any(|a| matches!(a, EditDetails::SetSpecies(_, PostSpecies::NotApplicable)))
    {
        actions.push(EditDetails::Example(id, false));
    }

    let before = PostState::of(db.post(&id));
    let post = db.post_mut(&id);
    let reverse: Vec<EditDetails> = actions
        .into_iter()
        .filter_map(|action| {
            assert_eq!(action.id(), id);
            apply_aux(action, post)
        })
        .collect();

    if !reverse.is_empty() {
        post.refresh();
        db.saved_posts.entry(id).or_insert(before);
        db.undo.push(Transaction { post: id, reverse });
        db.current_version.posts += 1;
    }
}

/// Undoes the latest change. Returns the id of the changed post.
pub fn undo_last(db: &mut Database) -> Option<PostId> {
    let transaction = db.undo.pop()?;
    let id = transaction.post;
    revert(transaction, db);

    Some(id)
}

/// Undoes the latest change of the given post.
pub fn undo_post(id: PostId, db: &mut Database) {
    if let Some(transaction) = db.undo.pop_post(id) {
        revert(transaction, db);
    }
}

fn revert(transaction: Transaction, db: &mut Database) {
    let before = PostState::of(db.post(&transaction.post));
    db.saved_posts.entry(transaction.post).or_insert(before);

    let post = db.post_mut(&transaction.post);
    for action in transaction.reverse.into_iter().rev() {
        apply_aux(action, post);
    }

    post.refresh();
    db.current_version.posts += 1;
}

fn apply_aux(action: EditDetails, post: &mut Post) -> Option<EditDetails> {
    match action {
        EditDetails::SetPublished(id, new_state) => {
            if post.published != new_state {
                let prev = post.published.clone();
                post.published = new_state;

                Some(EditDetails::SetPublished(id, prev))
            } else {
                None
            }
        }
        EditDetails::Example(id, flag) => {
            if post.is_example != flag {
                let prev = post.is_example;
                post.is_example = flag;

                Some(EditDetails::Example(id, prev))
            } else {
                None
            }
        }
        EditDetails::SetSpecies(id, species) => {
            if post.species != species {
                let prev = post.species.clone();
                post.species = species;

                Some(EditDetails::SetSpecies(id, prev))
            } else {
                None
            }
        }
        EditDetails::SetPolish(id, new) => {
            if post.pl != new {
                let prev = post.pl.clone();
                post.pl = new;

                Some(EditDetails::SetPolish(id, prev))
            } else {
                None
            }
        }
        EditDetails::SetEnglish(id, new) => {
            if post.en != new {
                let prev = post.en.clone();
                post.en = new;

                Some(EditDetails::SetEnglish(id, prev))
            } else {
                None
            }
        }
        EditDetails::SetTags(id, tags) => {
            if post.tags != tags {
                let prev = post.tags.clone();
                post.tags = tags;

                Some(EditDetails::SetTags(id, prev))
            } else {
                None
            }
        }
        EditDetails::SetSocialMediaLink(id, url, sml) => {
            let prev = match sml {
                SocialMediaLink::Facebook => &post.social_media.facebook_url,
                SocialMediaLink::Instagram => &post.social_media.instagram_url,
            };

            if url != *prev {
                let prev = prev.clone();
                match sml {
                    SocialMediaLink::Facebook => post.social_media.facebook_url = url,
                    SocialMediaLink::Instagram => post.social_media.instagram_url = url,
                };

                Some(EditDetails::SetSocialMediaLink(id, prev, sml))
            } else {
                None
            }
        }
        EditDetails::ToggleLabel(id, label) => {
            post.labels.toggle(label.clone());

            Some(EditDetails::ToggleLabel(id, label))
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Post;
    use crate::Species;
    use crate::SpeciesId;
    use std::path::Path;

    fn database() -> Database {
        let mut db = Database::new(Path::new("/tmp/db.toml"));
        db.posts.push(Post::default());
        db.posts.push(Post::default());
        db.refresh_all_records();

        db
    }

    fn species(name: &str) -> SpeciesId {
        SpeciesId::try_from(name.to_owned()).unwrap()
    }

    const A: PostId = PostId(0);
    const B: PostId = PostId(1);

    #[test]
    fn one_action_is_undone_at_once() {
        let mut db = database();
        apply(
            vec![
                EditDetails::SetPolish(A, "pl".to_owned()),
                EditDetails::SetEnglish(A, "en".to_owned()),
            ],
            &mut db,
        );

        assert_eq!(undo_last(&mut db), Some(A));
        assert_eq!(db.post(&A).pl, "");
        assert_eq!(db.post(&A).en, "");
        assert_eq!(undo_last(&mut db), None);
    }

    #[test]
    fn action_without_changes_is_not_recorded() {
        let mut db = database();
        apply(vec![EditDetails::SetPolish(A, String::new())], &mut db);

        assert!(!db.is_post_modified(A));
        assert_eq!(undo_last(&mut db), None);
    }

    #[test]
    fn latest_change_is_undone_first() {
        let mut db = database();
        apply(vec![EditDetails::SetPolish(A, "a".to_owned())], &mut db);
        apply(vec![EditDetails::SetPolish(B, "b".to_owned())], &mut db);

        assert_eq!(undo_last(&mut db), Some(B));
        assert_eq!(undo_last(&mut db), Some(A));
    }

    #[test]
    fn undo_of_post_skips_other_posts() {
        let mut db = database();
        apply(vec![EditDetails::SetPolish(A, "a".to_owned())], &mut db);
        apply(vec![EditDetails::SetPolish(B, "b".to_owned())], &mut db);

        undo_post(A, &mut db);

        assert_eq!(db.post(&A).pl, "");
        assert_eq!(db.post(&B).pl, "b");
        assert!(!db.is_post_modified(A));
        assert!(db.is_post_modified(B));
    }

    #[test]
    fn species_rename_updates_undo_stack() {
        let mut db = database();
        let entry = Species {
            latin: species("Aus bus").latin,
            ..Species::default()
        };
        db.add_species(&entry);
        let old = entry.id();

        let old = PostSpecies::Known(old);
        apply(vec![EditDetails::SetSpecies(A, old)], &mut db);
        apply(
            vec![EditDetails::SetSpecies(A, PostSpecies::Unset)],
            &mut db,
        );

        let mut renamed = db.species[0].clone();
        renamed.latin = species("Cus dus").latin;
        db.update_species(&renamed);

        undo_last(&mut db);
        assert_eq!(db.post(&A).species, PostSpecies::Known(renamed.id()));
    }

    #[test]
    fn post_without_species_is_not_an_example() {
        let mut db = database();
        let known = PostSpecies::Known(species("Aus bus"));
        apply(
            vec![
                EditDetails::SetSpecies(A, known.clone()),
                EditDetails::Example(A, true),
            ],
            &mut db,
        );

        apply(
            vec![EditDetails::SetSpecies(A, PostSpecies::NotApplicable)],
            &mut db,
        );
        assert!(!db.post(&A).is_example);

        undo_last(&mut db);
        assert_eq!(db.post(&A).species, known);
        assert!(db.post(&A).is_example);
    }

    #[test]
    fn saving_keeps_undo_stack() {
        let mut db = database();
        apply(vec![EditDetails::SetPolish(A, "a".to_owned())], &mut db);
        assert!(db.is_dirty());

        db.mark_saved();
        assert!(!db.is_dirty());
        assert!(!db.is_post_modified(A));
        assert!(db.can_undo_post(A));

        // undoing a saved change modifies the post again
        undo_last(&mut db);
        assert!(db.is_dirty());
        assert!(db.is_post_modified(A));

        // and repeating it brings back the saved state
        apply(vec![EditDetails::SetPolish(A, "a".to_owned())], &mut db);
        assert!(!db.is_dirty());
    }

    #[test]
    fn order_of_labels_is_not_a_change() {
        let mut db = database();
        for label in ["x", "y"] {
            apply(vec![EditDetails::ToggleLabel(A, label.to_owned())], &mut db);
        }
        db.mark_saved();

        apply(vec![EditDetails::ToggleLabel(A, "x".to_owned())], &mut db);
        assert!(db.is_dirty());
        undo_last(&mut db);
        assert!(!db.is_dirty());
    }
}
