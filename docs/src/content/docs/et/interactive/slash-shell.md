---
title: Kaldkriipsukäskude kest
description: Kelpi inline-interaktiivne kest koos reaalajas / menüü, Tab-täitmise ja seansiolekuga.
---

Käivitage `kelp` ilma alamkäsuta:

```bash
kelp
```

Interaktiivne kest töötab terminalis **inline**-režiimis, säilitades tavalise kerimisajaloo.

## Kiirklahvid

| Klahv | Tegevus |
| --- | --- |
| `/` | Avab reaalajas filtreeritava käsupaleti |
| `↑` / `↓` | Liigub menüüs või käsuajaloos |
| `Tab` | Täidab automaatselt käsud, tsoonid ja väljalaskenimed |
| `Enter` | Käivitab valitud käsu |
| `Esc` | Puhastab sisendrea |
| `Ctrl+C` / `Ctrl+D` | Tühjendab rea või väljub, kui rida on tühi |

## Kaldkriipsukäsud

| Käsk | Kasutus | Kirjeldus |
| --- | --- | --- |
| `/status` | `/status [zone] [-o table\|json\|yaml]` | Näitab Helmi väljalasete olekut |
| `/diff` | `/diff [zone] [-r <nimi>] [--context-lines <n>]` | Näitab värvilist manifestide erinevust |
| `/upgrade` | `/upgrade [zone]` | Uuendab sihttsoone paralleelselt |
| `/rollback` | `/rollback [zone] [-r <nimi>] [--revision <n>]` | Kerib väljalasked tagasi |
| `/history` | `/history [zone] [-r <nimi>] [--max <n>] [-o ...]` | Näitab revisjonide ajalugu |
| `/uninstall` | `/uninstall [zone] [-r <nimi>]` | Eemaldab väljalasked paralleelselt |
| `/build` | `/build [-b <tee>] [-p <fail>] [-t <zone>] [-o <fail>]` | Genereerib overlay YAML manifestid |
| `/validate` | `/validate` | Kontrollib `kelp.yaml` kehtivust |
| `/init` | `/init [--include-system] [--force]` | Tuvastab klastri ja loob `kelp.yaml` |
| `/habitats` | `/habitats` *(alias: `/zones`)* | Kuvab tsoonid, sildid ja välistused |
| `/releases` | `/releases` | Kuvab väljalasked ja ülekirjutused |
| `/context` | `/context [nimi\|clear]` | Kuvab või muudab Kubernetese konteksti |
| `/dry-run` | `/dry-run [on\|off]` | Lülitab seansi dry-run režiimi |
| `/config` | `/config [tee\|reload]` | Laadib uuesti või vahetab `kelp.yaml` faili |
| `/lang` | `/lang [en\|tr]` | Muudab CLI liidese keelt |
| `/clear` | `/clear` | Puhastab ekraani |
| `/help` | `/help` | Kuvab kõik kaldkriipsukäsud |
| `/exit` | `/exit` *(aliased: `/quit`, `/q`)* | Väljub kestast |
