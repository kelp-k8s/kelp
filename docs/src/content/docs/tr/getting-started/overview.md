---
title: Genel Bakış
description: Kelp'in ne işe yaradığını, habitat yapısını ve mevcut Helm akışınıza nasıl oturduğunu öğrenin.
---

**Kelp**, Rust ile yazılmış; onlarca Kubernetes namespace'i üzerindeki Helm release'lerini ve manifestleri tek komutla yönetmenizi sağlayan hızlı ve hafif bir CLI aracıdır.

## Hangi sorunu çözer?

Çoklu müşteri (*multi-tenant*), ortam (`staging`, `prod`) veya mikroservis grupları için onlarca namespace yönetirken klasik Helm kullanımı kırılgan kabuk döngülerine dönüşür:

- 15 ayrı namespace'e aynı chart'ı yaymak 15 ayrı `helm upgrade` komutu ve birini atlama riski demektir.
- Hangi namespace'te hangi revizyonun veya sürümün çalıştığını tek bakışta görmek için özel script'ler gerekir.
- Güncelleme öncesi canlı farkları incelemek veya hatalı bir sürümü tüm bölgede geri almak zaman alır.

## Kelp nasıl çalışır?

Kelp, mevcut Helm chart'larınızı değiştirmeden üzerine oturur:

1. **Keşfet (`kelp init`)** — Cluster'daki namespace ve Helm release'leri tarayıp `kelp.yaml` oluşturur.
2. **Habitat bölgeleri kur** — Namespace'leri açık `names` listesi, dinamik Kubernetes `labels` seçicileri ve `exclude` kurallarıyla grupla.
3. **Doğrula (`kelp validate`)** — Kırık bölge referanslarını ve eksik `values` dosyalarını çevrimdışı yakala.
4. **Önizle (`kelp diff`)** — Canlı manifestler (`helm get manifest`) ile yeni şablonlar (`helm template`) arasındaki farkı paralel incele.
5. **Paralel yönet** — `kelp upgrade`, `kelp rollback`, `kelp history`, `kelp uninstall` veya `kelp build` komutlarını tüm hedeflere tek seferde uygula.

## İki kullanım modu

- **İnteraktif mod (`kelp`)**: Canlı `/` komut menüsü, bölge/release Tab tamamlama ve `/context`, `/dry-run`, `/config`, `/lang` oturum durumu sunan inline terminal kabuğu.
- **Tek seferlik CLI (`kelp <komut>`)**: Script ve CI/CD pipeline'ları için `-y/--yes`, `-o json|yaml` ve `diff --exit-code` desteği.
