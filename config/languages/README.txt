KARMA DX12 - Language Packs Folder (karmaStuff\languages\)
============================================================

HOW TO SWITCH LANGUAGES:
- Open KARMA DX12 in-game (F7 or RB/R1 + D-Pad Down).
- Go to Settings -> Menu Language and press Left/Right to cycle live between
  English (built-in, 0.00 ms bypass) and any *.json pack installed in this folder.
- Your choice is saved automatically in karmaStuff\karmaConfig.ini (`[ui] language`).
- Press Ctrl + F7 at any time to hot-reload edited or newly added language packs.

INCLUDED LANGUAGE PACKS (10 LANGUAGES TOTAL):
- en-US.json  -> English Complete Master Template (leave untouched for 0.00 ms built-in English)
- de-DE.json  -> Deutsch
- es-ES.json  -> Español
- fr-FR.json  -> Français
- it-IT.json  -> Italiano
- pt-BR.json  -> Português (BR)
- ru-RU.json  -> Русский (RU)
- tr-TR.json  -> Türkçe
- zh-CN.json  -> 简体中文
- zh-TW.json  -> 繁體中文 (Traditional Chinese)

HOW TO CREATE YOUR OWN LANGUAGE PACK:
1. Copy `en-US.json` (which contains every menu label, title, prompt & footer
   description) to `<code>.json` such as `pl-PL.json` or `ja-JP.json`.
2. Edit `"code"`, `"name"`, and translate the values under `"strings"` using UTF-8.
   (Leave the English keys on the left side untouched!)
3. Missing keys automatically fall back to English — partial translations work cleanly.
