---
title: Ülevaade
description: Mis on Kelp, kuidas tsoonid töötavad ja kuidas see sobitub teie Helmi töövooga.
---

**Kelp** on kiire ja kerge Rustis kirjutatud CLI-tööriist Helmi väljalasete ja Kubernetese manifestide haldamiseks paljudes nimeruumides korraga.

## Millise probleemi see lahendab?

Kui haldate kümneid nimeruume klientide, keskkondade (`staging`, `prod`) või mikroteenuste lõikes, muutub tavaline Helmi kasutus habrasteks kesta-tsükliteks:

- Ühe chart'i uuendamine 15 nimeruumis tähendab 15 eraldi `helm upgrade` käsku ja 15 võimalust midagi vahele jätta.
- Ülevaate saamine sellest, milline versioon või revisjon igas nimeruumis töötab, nõuab käsitsi skriptimist.
- Manifestide võrdlemine enne uuendust või kogu keskkonna tagasikerimine võtab liiga palju aega.

## Kuidas Kelp töötab?

Kelp töötab otse teie olemasolevate Helmi chart'ide peal:

1. **Tuvasta (`kelp init`)** — Skannige olemasoleva klastri nimeruumid ja Helmi väljalasked faili `kelp.yaml`.
2. **Rühmita tsoonideks** — Ühendage nimeruumid eksplitsiitsete nimede (`names`), dünaamiliste Kubernetese siltide (`labels`) ja välistustega (`exclude`).
3. **Kontrolli (`kelp validate`)** — Leidke vigased tsooniviited või puuduvad `values` failid võrguühenduseta.
4. **Eelvaade (`kelp diff`)** — Võrrelge klastri manifeste (`helm get manifest`) ja värskelt renderdatud malle (`helm template`) paralleelselt.
5. **Halda paralleelselt** — Käivitage `kelp upgrade`, `kelp rollback`, `kelp history`, `kelp uninstall` või `kelp build` ühe käsuga kõigile sihitud nimeruumidele.
