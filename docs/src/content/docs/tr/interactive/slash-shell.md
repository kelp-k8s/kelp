---
title: Slash (/) Komut Kabuğu
description: Canlı / komut paleti, Tab tamamlama ve oturum durumu sunan interaktif Kelp kabuğu.
---

Argümansız `kelp` çalıştırarak interaktif kabuğu başlatın:

```bash
kelp
kelp --lang tr
```

İnteraktif kabuk terminal geçmişini koruyarak **inline** çalışır; uzun `diff` veya `status` çıktılarını rahatça yukarı kaydırıp kopyalayabilirsiniz.

## Klavye Kısayolları

| Tuş | İşlev |
| --- | --- |
| `/` | Canlı filtrelenen slash komut paletini açar |
| `↑` / `↓` | `/` menüsünde seçim değiştirir; menü kapalıyken komut geçmişinde gezer |
| `Tab` | Slash komutlarını, habitat bölgelerini ve release adlarını tamamlar |
| `Enter` | Seçili komutu veya girilen satırı çalıştırır |
| `Esc` | Mevcut satırı temizler |
| `Ctrl+A` / `Ctrl+E` | Satır başına / sonuna gider |
| `Ctrl+U` / `Ctrl+W` | Satır başına kadar / önceki kelimeyi siler |
| `Ctrl+C` | Dolu satırı temizler; satır boşsa oturumdan çıkar |
| `Ctrl+D` | Satır boşsa oturumdan çıkar |

## Tüm Slash Komutları

| Komut | Kullanım | Açıklama |
| --- | --- | --- |
| `/status` | `/status [zone] [-o table\|json\|yaml]` | Habitat bölgelerindeki Helm release durumlarını göster |
| `/diff` | `/diff [zone] [-r <ad>] [--context-lines <n>]` | Canlı manifestler ile yeni şablon arasındaki farkı göster |
| `/upgrade` | `/upgrade [zone]` | Hedef bölgeleri paralel güncelle |
| `/rollback` | `/rollback [zone] [-r <ad>] [--revision <n>]` | Hedef release'leri önceki revizyona geri al |
| `/history` | `/history [zone] [-r <ad>] [--max <n>] [-o ...]` | Helm revizyon geçmişini listele |
| `/uninstall` | `/uninstall [zone] [-r <ad>]` | Hedef release'leri paralel kaldır |
| `/build` | `/build [-b <yol>] [-p <dosya>] [-t <zone>] [-o <dosya>]` | Overlay YAML manifesti üret |
| `/validate` | `/validate` | `kelp.yaml` dosyasını doğrula |
| `/init` | `/init [--include-system] [--force]` | Cluster'ı tara ve `kelp.yaml` oluştur |
| `/habitats` | `/habitats` *(takma ad: `/zones`)* | Habitat bölgelerini, label ve exclude'ları listele |
| `/releases` | `/releases` | Release'leri ve bölge override'larını listele |
| `/context` | `/context [ad\|clear]` | Aktif Kubernetes context'ini gör veya değiştir |
| `/dry-run` | `/dry-run [on\|off]` | Oturum genelinde dry-run modunu aç/kapat |
| `/config` | `/config [yol\|reload]` | Aktif `kelp.yaml` yolunu yenile veya değiştir |
| `/lang` | `/lang [en\|tr]` | Arayüz dilini anlık İngilizce / Türkçe değiştir |
| `/clear` | `/clear` | Ekranı temizle ve karşılama kartını yeniden çiz |
| `/help` | `/help` | Tüm slash komutlarını listele |
| `/exit` | `/exit` *(takma adlar: `/quit`, `/q`)* | İnteraktif oturumdan çık |
