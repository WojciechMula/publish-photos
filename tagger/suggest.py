#!/usr/bin/env python3
"""Suggests tags for pictures using CLIP, locally.

Reads the database and writes tag-suggestions.toml next to it; the database
itself is not modified. Learns also from tag-fine.toml and
tag-rejected.toml. With --new it only classifies the given pictures, using the
classifier saved by the last full run. See README.md.
"""

import argparse
import fcntl
import json
import os
import pathlib
import sys
import tomllib
import zlib

MODEL_ID = "openai/clip-vit-base-patch32"
HOME = pathlib.Path(os.environ.get("XDG_DATA_HOME", pathlib.Path.home() / ".local/share"))
DATA = HOME / "photos-tagger"
MODEL_DIR = DATA / "model"
CLASSIFIER = DATA / "classifier.pt"

# suggested tag: (tags which mean it, description for the model, method)
# "trained" learns from tagged posts, "zero" only compares with the description.
CONCEPTS = {
    "insect": (["insect", "insects", "owad", "owady"], "an insect", "trained"),
    "spider": (["spider", "spiders", "pająk", "pająki"], "a spider", "trained"),
    "butterfly": (["butterfly", "motyl"], "a butterfly", "trained"),
    "moth": (["moth", "ćma"], "a moth", "trained"),
    "beetle": (["beetle", "chrząszcz"], "a beetle", "zero"),
    "shieldbug": (["shieldbug", "pluskwiak"], "a shield bug", "zero"),
    "spidersweb": (["spidersweb", "pajęczyna"], "a spider web", "zero"),
    "flowers": (["flowers", "flower", "kwiaty", "kwiat"], "flowers", "trained"),
    "mushrooms": (["mushrooms", "mushroom", "grzyby", "grzyb"], "mushrooms", "trained"),
    "leaf": (["leaf", "leaves", "liść", "liście"], "a leaf", "trained"),
    "grass": (["grass", "trawa"], "grass", "trained"),
    "meadow": (["meadow", "łąka"], "a meadow", "trained"),
    "forest": (["forest", "las"], "a forest", "trained"),
    "autumn": (["autumn", "jesień"], "autumn", "trained"),
    "sunset": (["sunset", "zachód"], "a sunset", "trained"),
    "kitku": (["kitku", "cat", "kot"], "a cat", "trained"),
    "landscape": (["landscape", "krajobraz"], "a landscape", "fixed"),
}
# Similarity above which "landscape" is suggested: there are too few tagged
# examples to derive it.
LANDSCAPE_THRESHOLD = 0.265
# How much more a rejected suggestion counts than a tag which is just missing.
REJECTED_WEIGHT = 3


def download():
    from transformers import CLIPModel, CLIPProcessor

    CLIPModel.from_pretrained(MODEL_ID).save_pretrained(MODEL_DIR)
    CLIPProcessor.from_pretrained(MODEL_ID).save_pretrained(MODEL_DIR)
    print(f"model saved to {MODEL_DIR}")


def load_model():
    from transformers import CLIPModel, CLIPProcessor

    if not (MODEL_DIR / "config.json").is_file():
        sys.exit(f"no model in {MODEL_DIR}; run once with --download")
    model = CLIPModel.from_pretrained(MODEL_DIR, local_files_only=True).eval()
    return model, CLIPProcessor.from_pretrained(MODEL_DIR, local_files_only=True)


def normalized(output):
    import torch

    x = output if torch.is_tensor(output) else output.pooler_output
    return x / x.norm(dim=-1, keepdim=True)


def embed(root, paths, model, processor):
    """Returns picture vectors, computing only the ones not cached yet."""
    import numpy as np
    import torch
    from PIL import Image

    cache_path = DATA / "vectors.npz"
    cache = {}
    if cache_path.is_file():
        with np.load(cache_path) as data:
            cache = {k: (m, v) for k, m, v in zip(data["paths"], data["mtimes"], data["vectors"])}

    mtimes = {p: (root / p).stat().st_mtime_ns for p in paths}
    missing = [p for p in paths if p not in cache or cache[p][0] != mtimes[p]]

    def save():
        DATA.mkdir(parents=True, exist_ok=True)
        tmp = DATA / "vectors.tmp.npz"
        np.savez(
            tmp,
            paths=np.array(list(cache)),
            mtimes=np.array([m for m, _ in cache.values()]),
            vectors=np.stack([v for _, v in cache.values()]),
        )
        tmp.replace(cache_path)

    for start in range(0, len(missing), 32):
        batch, images = [], []
        for path in missing[start : start + 32]:
            try:
                image = Image.open(root / path)
                image.draft("RGB", (448, 448))
                images.append(image.convert("RGB"))
                batch.append(path)
            except OSError as error:
                print(f"skipping {path}: {error}", file=sys.stderr)
        if not batch:
            continue
        with torch.inference_mode():
            inputs = processor(images=images, return_tensors="pt")
            vectors = normalized(model.get_image_features(**inputs)).numpy()
        cache.update((p, (mtimes[p], v)) for p, v in zip(batch, vectors))
        if start % 640 == 0:
            print(f"embedding {start}/{len(missing)}", flush=True)
            save()
    if missing:
        save()

    known = [p for p in paths if p in cache]
    return known, torch.from_numpy(np.stack([cache[p][1] for p in known]))


def best_threshold(scores, truth, weight):
    """Threshold which maximizes F1."""
    order = scores.argsort(descending=True)
    hits = (truth * weight)[order].cumsum(0)
    f1 = 2 * hits / (weight[order].cumsum(0) + (truth * weight).sum())
    return float(scores[order][f1.argmax()])


def train(x, y, weight):
    """Logistic regression; examples of zero weight are ignored."""
    import torch

    torch.manual_seed(0)
    linear = torch.nn.Linear(x.shape[1], y.shape[1])
    optimizer = torch.optim.Adam(linear.parameters(), lr=0.05)
    for _ in range(400):
        optimizer.zero_grad()
        loss = torch.nn.functional.binary_cross_entropy_with_logits(linear(x * 10), y, reduction="none")
        loss = (loss * weight).sum(0) / weight.sum(0).clamp(min=1)
        (loss.sum() + 0.001 * linear.weight.pow(2).sum()).backward()
        optimizer.step()

    return linear


def classify(x, text_scores, classifier):
    """Returns a matrix of booleans: picture x concept."""
    import torch

    with torch.inference_mode():
        trained = x * 10 @ classifier["weight"].T + classifier["bias"]
    by_text = torch.tensor([c[2] != "trained" for c in CONCEPTS.values()])
    return torch.where(by_text, text_scores, trained) >= classifier["threshold"]


def fit(x, text_scores, tags, days, fine, rejected):
    """Trains the classifier and chooses its thresholds."""
    import torch

    names = list(CONCEPTS)
    y = torch.tensor([[float(bool(set(CONCEPTS[n][0]) & t)) for n in names] for t in tags])
    tagged = [i for i, t in enumerate(tags) if t]

    # A tagged post says "no" to every tag it lacks. A rejected suggestion says
    # it louder, and it says nothing about other tags of an untagged post.
    weight = torch.zeros(len(tags), len(names))
    weight[tagged] = 1
    # A tag which fits, but was not added, is a "yes" nevertheless.
    for i, accepted in enumerate(fine):
        for j, name in enumerate(names):
            if name in accepted:
                y[i, j] = weight[i, j] = 1
    for i, rejections in enumerate(rejected):
        for j, name in enumerate(names):
            if name in rejections and not y[i, j]:
                weight[i, j] = REJECTED_WEIGHT
    used = [i for i in range(len(tags)) if weight[i].any()]
    if not used:
        sys.exit("no tagged posts to learn from")

    # Thresholds come from scores of pictures not seen during training. Pictures
    # from the same day are near duplicates, so they are held out together.
    # A day keeps its group between runs, so new answers about one tag do not
    # reshuffle the others.
    fold_of = {day: zlib.crc32(day.encode()) % 5 for day in days}
    held_out = torch.zeros(len(tags), len(names))
    for fold in range(5):
        test = [i for i in used if fold_of[days[i]] == fold]
        rest = [i for i in used if fold_of[days[i]] != fold]
        if test and rest:
            linear = train(x[rest], y[rest], weight[rest])
            with torch.inference_mode():
                held_out[test] = linear(x[test] * 10)
    linear = train(x[used], y[used], weight[used])

    # a concept of infinite threshold is never suggested
    threshold = torch.full((len(names),), float("inf"))
    for j, name in enumerate(names):
        method = CONCEPTS[name][2]
        if method == "fixed":
            threshold[j] = LANDSCAPE_THRESHOLD
        elif y[used, j].sum() < 20:
            print(f"{name}: fewer than 20 tagged posts, skipped")
        else:
            scores = held_out if method == "trained" else text_scores
            threshold[j] = best_threshold(scores[used, j], y[used, j], weight[used, j])
    return {
        "concepts": names,
        "weight": linear.weight.detach(),
        "bias": linear.bias.detach(),
        "threshold": threshold,
    }


def score_texts(x, model, processor):
    import torch

    with torch.inference_mode():
        texts = [f"a photo of {c[1]}" for c in CONCEPTS.values()]
        inputs = processor(text=texts, return_tensors="pt", padding=True)
        return x @ normalized(model.get_text_features(**inputs)).T


def read_table(path, key):
    """A table of a TOML file written by this script or the GUI, if present."""
    if not path.is_file():
        return {}
    with open(path, "rb") as file:
        return tomllib.load(file)[key]


def write_suggestions(output, suggestions):
    lines = ["# generated by tagger/suggest.py", "[suggestions]"]
    # JSON strings and arrays of strings are valid TOML
    lines += [f"{json.dumps(p)} = {json.dumps(new)}" for p, new in suggestions.items()]
    tmp = output.with_suffix(".tmp")
    tmp.write_text("\n".join(lines) + "\n", encoding="utf-8")
    tmp.replace(output)


def suggest_all(db):
    """Trains on the whole database and classifies all its pictures."""
    import torch

    with open(db, "rb") as file:
        posts = tomllib.load(file)["posts"]
    root = db.resolve().parent
    tags = {p["file"]["rel_path"]: set(p.get("tags", [])) for p in posts}
    paths = [p for p in tags if (root / p).is_file()]
    fine = read_table(root / "tag-fine.toml", "fine")
    rejected = read_table(root / "tag-rejected.toml", "rejected")

    model, processor = load_model()
    paths, x = embed(root, paths, model, processor)
    text_scores = score_texts(x, model, processor)
    classifier = fit(
        x,
        text_scores,
        [tags[p] for p in paths],
        [str(pathlib.PurePath(p).parent) for p in paths],
        [set(fine.get(p, [])) for p in paths],
        [set(rejected.get(p, [])) for p in paths],
    )
    torch.save(classifier, CLASSIFIER)

    # Every classified picture is listed, even without any suggestion, which
    # tells the GUI that it is not a new one.
    suggestions = {}
    for path, row in zip(paths, classify(x, text_scores, classifier).tolist()):
        # only what the post does not have yet
        suggestions[path] = [
            n
            for n, hit in zip(CONCEPTS, row)
            if hit
            and not set(CONCEPTS[n][0]) & tags[path]
            and n not in fine.get(path, [])
            and n not in rejected.get(path, [])
        ]
    output = root / "tag-suggestions.toml"
    write_suggestions(output, suggestions)
    count = sum(map(len, suggestions.values()))
    print(f"{count} suggestions for {sum(map(bool, suggestions.values()))} posts written to {output}")


def suggest_new(db, paths):
    """Classifies the given pictures and adds them to the suggestions."""
    import torch

    if not CLASSIFIER.is_file():
        sys.exit("no classifier yet; run once without --new")
    classifier = torch.load(CLASSIFIER, weights_only=True)
    if classifier["concepts"] != list(CONCEPTS):
        sys.exit("the set of tags has changed; run once without --new")

    root = db.resolve().parent
    paths = [p for p in paths if (root / p).is_file()]
    if not paths:
        return
    model, processor = load_model()
    paths, x = embed(root, paths, model, processor)
    result = classify(x, score_texts(x, model, processor), classifier)

    output = root / "tag-suggestions.toml"
    suggestions = read_table(output, "suggestions")
    for path, row in zip(paths, result.tolist()):
        suggestions[path] = [n for n, hit in zip(CONCEPTS, row) if hit]
    write_suggestions(output, suggestions)
    print(f"{len(paths)} pictures classified")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("db", type=pathlib.Path, nargs="?", help="path to db.toml")
    parser.add_argument("--download", action="store_true", help="fetch the model; needs the internet")
    parser.add_argument(
        "--new",
        action="store_true",
        help="only classify pictures listed on stdin, as a JSON array of paths relative to the database",
    )
    args = parser.parse_args()

    if args.download:
        download()
    else:
        # never touch the network
        os.environ["HF_HUB_OFFLINE"] = "1"
    if args.db is None:
        if not args.download:
            parser.error("path to db.toml is required")
        return

    DATA.mkdir(parents=True, exist_ok=True)
    # runs started by hand and by the GUI must not overwrite each other
    with open(DATA / "lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if args.new:
            suggest_new(args.db, json.load(sys.stdin))
        else:
            suggest_all(args.db)


if __name__ == "__main__":
    main()
