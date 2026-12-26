# Tag suggestions

`suggest.py` looks at the pictures with CLIP and proposes tags. It writes
`tag-suggestions.toml` next to the database; the database is not modified.
The GUI shows the suggestions after the tags of a post, where a click accepts
them (and it can be undone).

Everything runs on this machine. The internet is needed only for the setup:

    python3 -m venv tagger/.venv
    tagger/.venv/bin/pip install -r tagger/requirements.txt
    tagger/.venv/bin/python tagger/suggest.py --download

Then, offline:

    tagger/.venv/bin/python tagger/suggest.py ~/000-photos/db.toml

Run it again after adding pictures (save the database first), or after tagging
more posts, then restart the GUI.

The model itself is pretrained by OpenAI and never changes. On each run a small
classifier is trained on top of it from the tagged posts. Some tags only compare
the picture with a description; see `CONCEPTS` in `suggest.py`, where new tags
can be added.

Files kept in `~/.local/share/photos-tagger/`: the model and the cached picture
vectors.
