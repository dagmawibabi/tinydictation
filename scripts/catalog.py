"""Builds src-tauri/catalog.json: every TinyASR language, its model file, pinned checksum and published error rate.

    python scripts/catalog.py

Run it again to move to a newer model release; the checksums and the revision are baked into the app.
"""
import json, re, urllib.request, pathlib

REPO = "TelegramMessenger/TinyASR"
LIBRARY_VERSION = 10  # tinyasr::version() of the vendored library
ROOT = pathlib.Path(__file__).resolve().parent.parent
NAMES = {
    "af": "Afrikaans", "am": "Amharic", "ar": "Arabic", "ar-EG": "Arabic (Egypt)", "ar-Levantine": "Arabic (Levantine)",
    "ar-Gulf": "Arabic (Gulf)", "ar-IQ": "Arabic (Iraq)", "ar-MA": "Arabic (Morocco)", "ar-DZ": "Arabic (Algeria)",
    "ar-TN": "Arabic (Tunisia)", "ar-LY": "Arabic (Libya)", "ar-SD": "Arabic (Sudan)", "ar-YE": "Arabic (Yemen)",
    "ar-MR": "Arabic (Mauritania)", "as": "Assamese", "az": "Azerbaijani", "ba": "Bashkir", "be": "Belarusian",
    "bg": "Bulgarian", "bn": "Bengali", "bs": "Bosnian", "cs": "Czech", "da": "Danish", "de": "German", "el": "Greek",
    "en": "English", "es": "Spanish", "et": "Estonian", "fa": "Persian", "fi": "Finnish", "fr": "French",
    "gu": "Gujarati", "he": "Hebrew", "hi": "Hindi", "hi-Deva": "Hindi (Devanagari only)", "hr": "Croatian",
    "hu": "Hungarian", "hy": "Armenian", "id": "Indonesian", "is": "Icelandic", "it": "Italian",
    "ja": "Japanese (Kanji + Kana)", "ja-Hira": "Japanese (Hiragana)", "ja-Kana": "Japanese (Katakana)",
    "ka": "Georgian", "kk": "Kazakh", "km": "Khmer", "kn": "Kannada", "ko": "Korean",
    "ku-Kurmanji": "Kurdish (Kurmanji)", "ku-Sorani": "Kurdish (Sorani)", "ky": "Kyrgyz", "lo": "Lao",
    "lt": "Lithuanian", "lv": "Latvian", "mk": "Macedonian", "ml": "Malayalam", "mn": "Mongolian", "mr": "Marathi",
    "mr-Deva": "Marathi (Devanagari only)", "ms": "Malay", "my": "Burmese", "nl": "Dutch",
    "no-Bokmål": "Norwegian (Bokmål)", "no-Nynorsk": "Norwegian (Nynorsk)", "or": "Odia", "pa": "Punjabi",
    "pl": "Polish", "pt": "Portuguese", "ro": "Romanian", "ru": "Russian", "si": "Sinhala", "sk": "Slovak",
    "sl": "Slovenian", "sq": "Albanian", "sr": "Serbian (Cyrillic)", "sr-Latn": "Serbian (Latin)", "sv": "Swedish",
    "ta": "Tamil", "te": "Telugu", "tg": "Tajik", "th": "Thai", "tk": "Turkmen", "tr": "Turkish", "tt": "Tatar",
    "uk": "Ukrainian", "ur": "Urdu", "uz-Latn": "Uzbek (Latin)", "uz-Latin-Russian": "Uzbek (Mixed)",
    "uz-Cyrl": "Uzbek (Cyrillic)", "vi": "Vietnamese", "yue": "Cantonese", "zh-Hans": "Chinese (Simplified)",
    "zh-Hant": "Chinese (Traditional)",
}


def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "generic-client"}), timeout=30) as r:
        return r.read().decode("utf8")


rev = json.loads(get(f"https://huggingface.co/api/models/{REPO}"))["sha"]
raw = f"https://huggingface.co/{REPO}/resolve/{rev}"
tree = {f["path"].split("/")[-1]: f for f in json.loads(get(f"https://huggingface.co/api/models/{REPO}/tree/{rev}/models"))}
entries = [e for e in json.loads(get(f"{raw}/models.json")) if e["version"] <= LIBRARY_VERSION]

# The first figure after a language's name in the README table: FLEURS, WER (or CER where words are not spaced).
rates = {}
for name, cell in re.findall(r"<td>([^/]*?(?:<a[^>]*>[^<]*</a>)?)</td><td[^>]*>(.*?)</td>", get(f"{raw}/README.md")):
    cell = re.sub(r"<[^>]+>", "", cell).split("/")
    try:
        rates[re.sub(r"<[^>]+>", "", name).strip()] = (float(cell[0]), "WER" if len(cell) > 1 else "CER")
    except ValueError:
        pass


def file(name):
    return {"file": name, "size": tree[name]["size"], "sha256": tree[name]["lfs"]["oid"]}


packs, langs = [], {}
for e in entries:
    name = e["model"].split("/")[-1]
    if not name.endswith(".tzf.gz"):
        continue
    packs.append(file(name))
    for code in e["languages"]:
        rate = rates.get(NAMES[code])
        langs.setdefault(code, {"code": code, "name": NAMES[code], "pack": len(packs) - 1,
                                "rate": rate and rate[0], "metric": rate and rate[1]})

out = {"revision": rev, "vad": file("silero_vad.onnx.gz"), "packs": packs, "languages": sorted(langs.values(), key=lambda l: l["name"])}
(ROOT / "src-tauri/catalog.json").write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n", encoding="utf8")
print(len(packs), "packs,", len(langs), "languages; no published rate:", ", ".join(l["code"] for l in langs.values() if not l["rate"]))
