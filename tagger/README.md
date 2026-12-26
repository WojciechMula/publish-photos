# Tag suggestions

`suggest.py` looks at the pictures with CLIP and proposes tags. It writes
`tag-suggestions.toml` next to the database; the database is not modified.
The GUI shows the suggestions after the tags of a post, where a click accepts
them (and it can be undone).

Each suggestion has three answers:

- `+ tag` adds it to the post. It is learnt as any other tag, once the database
  is saved.
- the check mark: the tag fits, but is not added. Saved in `tag-fine.toml`.
- the cross: the tag is wrong. Saved in `tag-rejected.toml`.

"Review" opens a window which answers all suggestions of a post at once.

The last two are saved at once, next to the database, and such tags are not
suggested again. The next run learns from them. Ignored suggestions of an
untagged post teach nothing; a tagged post counts as not having the tags it
lacks.

Everything runs on this machine. The internet is needed only for the setup:

    python3 -m venv tagger/.venv
    tagger/.venv/bin/pip install -r tagger/requirements.txt
    tagger/.venv/bin/python tagger/suggest.py --download

Then, offline:

    tagger/.venv/bin/python tagger/suggest.py ~/000-photos/db.toml

A full run trains the classifier, saves it, and classifies all pictures. Run it
again after tagging or answering more posts, then restart the GUI.

New pictures need no action: at startup and after a database refresh the GUI
runs `suggest.py --new` in the background, which classifies them with the saved
classifier.

The model itself is pretrained by OpenAI and never changes. On each run a small
classifier is trained on top of it from the tagged posts. Some tags only compare
the picture with a description; see `CONCEPTS` in `suggest.py`, where new tags
can be added.

Files kept in `~/.local/share/photos-tagger/`: the model, the classifier and
the cached picture vectors.
