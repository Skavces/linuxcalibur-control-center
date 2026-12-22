# linuxcalibur-control-center

[Türkçe](#türkçe) · [English](#english)

![Sistem Modu sayfası / System Mode page](screenshots/sistem-modu.png)

![LED Kontrol sayfası / LED Control page](screenshots/led-kontrol.png)

## Türkçe

Casper Excalibur G770 Control Center yerine Linux’ta kullanılabilen, Rust ile yazılmış bir terminal uygulaması. Klavye RGB aydınlatmasını ve güç modunu (Ofis, Oyun, Yüksek Performans) ayarlar. CPU ve GPU sıcaklıklarını, fan devirlerini (RPM), CPU yükü ve frekansını, RAM ve disk kullanımını salt okunur olarak gösterir. Manuel fan kontrolü yoktur. Terminal arayüzü (TUI) Türkçedir.

**Donanım desteği** yalnızca `NLAK 001` anakartıyla sınırlıdır. Uygulama BIOS `CP221` ile ve yalnızca Arch Linux’ta test edilmiştir; diğer dağıtımlarda denenmemiştir. Diğer anakartlarda ACPI erişimi reddedilir. Güç modu yazılmadan önce ürün yazılımının bildirdiği BIOS sürümünün en az `0x104` olduğu doğrulanır.

### Gereksinimler ve kurulum

- Kaynaktan derlemek için Linux, Rust 1.89 veya üzeri ve Cargo gerekir.
- Gerçek donanıma erişmek için root yetkisi ve yüklü `acpi_call` çekirdek modülü gerekir.
- TUI için en az 100 sütun × 30 satırlık bir terminal gerekir. Varsayılan simgeler Nerd Font kullanır. Nerd Font olmadan `EXCALIBUR_ICONS=ascii` veya `EXCALIBUR_ICONS=unicode` ayarlanabilir.

Arch Linux’ta varsayılan `linux` çekirdeği için şu komutları çalıştırın. Farklı bir çekirdek kullanıyorsanız ona uygun başlık paketini kurun. [ArchWiki DKMS belgesi](https://wiki.archlinux.org/title/DKMS)

```sh
sudo pacman -S acpi_call-dkms linux-headers dkms
sudo modprobe acpi_call
```

Arch Linux’ta derleme yapmadan kurmak için hazır paketi kullanmanız önerilir.

```sh
curl -LO https://github.com/Skavces/linuxcalibur-control-center/releases/download/v0.1.1/linuxcalibur-control-center-0.1.1-1-x86_64.pkg.tar.zst
sudo pacman -U ./linuxcalibur-control-center-0.1.1-1-x86_64.pkg.tar.zst
```

Paket, uygulama menüsüne **Linuxcalibur Control Center** öğesini ekler. Bu öğe bir terminal açar ve `sudo` parolanızı ister. TUI’yi `sudo linuxcalibur-control-center` ile de açabilirsiniz.

Henüz AUR paketi yoktur. Alternatif olarak depodaki `PKGBUILD` ile `v0.1.1` paketini derleyip kurabilirsiniz.

```sh
git clone https://github.com/Skavces/linuxcalibur-control-center.git
cd linuxcalibur-control-center/packaging
makepkg -si
```

Paket kurmak istemiyorsanız depo kökünden derleyin ve TUI’yi açmak için programı argümansız çalıştırın.

```sh
cargo build --release
sudo ./target/release/linuxcalibur-control-center
```

### TUI kullanımı

| Sayfa | Tuşlar ve işlemler |
| --- | --- |
| Genel | `F1` Sistem Modu’nu, `F2` LED Kontrol’ü açar. `q`, `Esc` veya `Ctrl+C` ile çıkılır. Metin düzenlerken `Esc` düzenlemeyi iptal eder. |
| Sistem Modu | `←` / `→` veya `Shift+Tab` / `Tab` ile mod seçilir, `Enter` ile uygulanır. Mod sekmesine fareyle tıklamak modu doğrudan uygular. |
| LED Kontrol | `Tab` / `Shift+Tab` ile odak değiştirilir. Bölge odağındayken `←` / `→` bölgeler arasında geçer, `↑` / `↓` bir RGB kanalı seçer. Kanal seçildikten sonra `←` / `→` değeri 8, `Shift+←` / `Shift+→` ise 1 birim değiştirir. Efekt ve parlaklık odaklarındayken ok tuşları ilgili ayarı değiştirir. Renk çarkı fareyle de kullanılabilir. |
| LED kısayolları | `x` ile altı haneli `RRGGBB` girilir, `c` seçili rengi üç bölgeye kopyalar, `Space` ışığı açar veya kapatır, `r` varsayılanları uygular. `a` veya Tanımlar paneli dışında `Enter` LED ayarlarını uygular. |
| Tanımlar | `1`–`9` ilgili tanımı uygular. Panelde `↑` / `↓` ile gezinilir ve `Enter` ile seçili tanım uygulanır veya yeni tanım eklenir. `s` kaydeder, `n` yeniden adlandırır, `Del` veya `d` ile silme başlatılır ve aynı tuşa tekrar basılarak onaylanır. |

### Komut satırı ve kayıtlar

Donanıma erişen komutları `sudo linuxcalibur-control-center` sonuna ekleyin. Programı depoda derlediyseniz `./target/release/linuxcalibur-control-center` yolunu kullanın.

- `status` — CPU ve GPU sıcaklıklarını ve fan devirlerini gösterir.
- `led --zone kbd --color FF0000 --level 2 --effect 1` — üç klavye bölgesini statik kırmızıya ayarlar. `--zone` için `kbd`, `all`, `bias`, `logo` veya `3`–`8` kabul edilir. Renk altı onaltılık haneden oluşur. Parlaklık düzeyi `0`–`2`, efekt kodu `0` (kapalı), `1` (statik), `3` (nefes), `6` (renkli döngü) veya `7` (dinamik ışık) olabilir.
- `mode ofis`, `mode oyun`, `mode performans` — ilgili güç modunu uygular ve kaydeder.
- `preset list` — tanımları listeler. `preset apply 1` veya `preset apply "Tanım 1"` tanımı sıra numarası ya da adıyla uygular.
- `apply` — mevcut kayıtlı LED ayarını ve güç modunu yeniden uygular.
- `help`, `--help`, `-h` — komut yardımını gösterir.

LED ayarları `state`, son uygulanan güç modu `power`, özel tanımlar ise `presets` dosyasında tutulur. Varsayılan kayıt dizini root için `/var/lib/linuxcalibur-control-center`, diğer kullanıcılar için `$XDG_STATE_HOME/linuxcalibur-control-center` veya `~/.local/state/linuxcalibur-control-center` dizinidir. Boş olmayan `EXCALIBUR_STATE_DIR` bu konumu değiştirir.

### Ayarları açılışta geri yükleme

systemd servisi, çekirdek modülleri yüklendikten sonra kayıtlı LED ayarlarını ve güç modunu geri yükler. Arch Linux’ta `acpi_call-dkms` paketinin sağladığı yapılandırma, `acpi_call` modülünü açılışta yükler. Servis, varsayılan root kayıt dizininde `state` veya `power` dosyalarından en az biri varsa çalışır.

Paketle kurduysanız program ve servis dosyası zaten yerindedir: `sudo linuxcalibur-control-center` ile ayarlarınızı uygulayın, sonra `sudo systemctl enable --now linuxcalibur-control-center.service` çalıştırın. Kaldırmak için servisi `disable --now` ile kapatıp `sudo pacman -R linuxcalibur-control-center` kullanın. Daha önce kaynaktan kurduysanız paketi kurmadan önce aşağıdaki kaldırma komutlarını çalıştırın.

Kaynak koddan kurulum için depo kökünde şu komutları çalıştırın. Son komut, servis dosyasındaki `ExecStart` yolunu bu kurulum için `/usr/local/bin` olarak değiştirir.

```sh
cargo build --release
sudo install -Dm755 target/release/linuxcalibur-control-center /usr/local/bin/linuxcalibur-control-center
sed 's|^ExecStart=/usr/bin/|ExecStart=/usr/local/bin/|' packaging/linuxcalibur-control-center.service \
  | sudo tee /etc/systemd/system/linuxcalibur-control-center.service >/dev/null
```

Geri yüklemek istediğiniz LED ayarlarını ve güç modunu kaydetmek için önce `sudo /usr/local/bin/linuxcalibur-control-center` ile TUI’yi açın ve her birini en az bir kez uygulayın. Ardından aşağıdaki komutlarla servisi etkinleştirin ve hemen çalıştırın.

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now linuxcalibur-control-center.service
```

Servisin durumunu ve bu açılışa ait günlüklerini görmek için şu komutları kullanın. Tek seferlik servis, başarılı bir çalıştırmanın ardından `inactive (dead)` olarak görünebilir. Kayıtlı ayar yoksa servis atlanır ve yine `inactive (dead)` görünür.

```sh
systemctl status linuxcalibur-control-center.service
sudo journalctl -b -u linuxcalibur-control-center.service
```

Servisi ve programı kaldırmak için şu komutları çalıştırın. Kayıtlı ayarlar `/var/lib/linuxcalibur-control-center` dizininde kalır; istemiyorsanız ayrıca silin.

```sh
sudo systemctl disable --now linuxcalibur-control-center.service
sudo rm /etc/systemd/system/linuxcalibur-control-center.service
sudo rm /usr/local/bin/linuxcalibur-control-center
sudo systemctl daemon-reload
```

### Donanım olmadan deneme

`EXCALIBUR_FAKE=1` bellek içi arka ucu seçer. ACPI erişimi, root yetkisi veya çekirdek modülü gerekmez. Sıcaklık ve fan değerleri örnektir. Uygulama CPU yükü ve frekansı ile RAM ve disk kullanımını çalıştığı sistemden okur. TUI ve kayıt kullanan komutlar için boş olmayan `EXCALIBUR_STATE_DIR` gerekir. `status` ve yardım komutları kayıt dizini gerektirmez.

```sh
EXCALIBUR_FAKE=1 ./target/release/linuxcalibur-control-center status
demo_state_dir=$(mktemp -d)
EXCALIBUR_FAKE=1 EXCALIBUR_STATE_DIR="$demo_state_dir" EXCALIBUR_ICONS=ascii \
  ./target/release/linuxcalibur-control-center
```

### Bilinen sınırlamalar ve sorumluluk

Radar grafiğindeki değerler temsili tahminlerdir. Oyun modunun etkisi ölçülmemiştir. Klavye ayarı kayıtlıyken `bias` ve `logo` bölgelerine yapılan yazmalar kaydedilmez ve açılışta geri gelmez.

Bu proje gayriresmîdir ve Casper ile bağlantısı yoktur. ACPI üzerinden ürün yazılımına yazar. Kullanımdan doğan risk size aittir.

### Önceki çalışmalar

- [mert-kurttutan/cecc-linux](https://github.com/mert-kurttutan/cecc-linux)
- [aspidovss/open-uniwill-cc](https://github.com/aspidovss/open-uniwill-cc)
- [czyj1145/Q-Control](https://github.com/czyj1145/Q-Control)
- [betelqeyza/excalibur-wmi](https://github.com/betelqeyza/excalibur-wmi)
- [thekayrasari/excalibur](https://github.com/thekayrasari/excalibur)
- [soldsawn/ExcaliburReimagined](https://github.com/soldsawn/ExcaliburReimagined)

### Lisans

[MIT](LICENSE)

## English

A Rust terminal application that replaces the Casper Excalibur G770 Control Center on Linux. It controls keyboard RGB lighting and power modes (Office, Gaming, High Performance). It provides read-only monitoring of CPU and GPU temperatures, fan speeds (RPM), CPU load and frequency, and RAM and disk usage. There is no manual fan control. The terminal user interface (TUI) is in Turkish.

**Hardware support** is limited to the `NLAK 001` board. The application was tested on BIOS `CP221` and on Arch Linux only; other distributions are untested. ACPI access is refused on other boards. Before writing a power mode, the application verifies that the BIOS version reported by the firmware is at least `0x104`.

### Requirements and setup

- Building from source requires Linux, Rust 1.89 or later, and Cargo.
- Hardware access requires root privileges and the loaded `acpi_call` kernel module.
- The TUI requires a terminal of at least 100 columns × 30 rows. The default icons use a Nerd Font. Set `EXCALIBUR_ICONS=ascii` or `EXCALIBUR_ICONS=unicode` to use other icons without a Nerd Font.

On Arch Linux, run these commands for the default `linux` kernel. If you use a different kernel, install its matching headers. [ArchWiki DKMS documentation](https://wiki.archlinux.org/title/DKMS)

```sh
sudo pacman -S acpi_call-dkms linux-headers dkms
sudo modprobe acpi_call
```

On Arch Linux, the prebuilt package is the recommended way to install without compiling.

```sh
curl -LO https://github.com/Skavces/linuxcalibur-control-center/releases/download/v0.1.1/linuxcalibur-control-center-0.1.1-1-x86_64.pkg.tar.zst
sudo pacman -U ./linuxcalibur-control-center-0.1.1-1-x86_64.pkg.tar.zst
```

The package adds **Linuxcalibur Control Center** to the application menu. It opens a terminal and prompts for your `sudo` password. You can also run the TUI with `sudo linuxcalibur-control-center`.

There is no AUR package yet. You can also build and install the `v0.1.1` package using the `PKGBUILD` in this repository.

```sh
git clone https://github.com/Skavces/linuxcalibur-control-center.git
cd linuxcalibur-control-center/packaging
makepkg -si
```

If you prefer not to install a package, build from the repository root and run the program without arguments to open the TUI.

```sh
cargo build --release
sudo ./target/release/linuxcalibur-control-center
```

### TUI usage

| Page | Keys and actions |
| --- | --- |
| General | `F1` opens System Mode (`Sistem Modu`) and `F2` opens LED Control (`LED Kontrol`). `q`, `Esc`, or `Ctrl+C` quits. `Esc` cancels text editing while an input is active. |
| System Mode | `←` / `→` or `Shift+Tab` / `Tab` selects a mode and `Enter` applies it. Clicking a mode tab applies it immediately. |
| LED Control | `Tab` / `Shift+Tab` moves focus. With a zone focused, `←` / `→` switches zones and `↑` / `↓` selects an RGB channel. After selecting a channel, `←` / `→` changes its value by 8 and `Shift+←` / `Shift+→` changes it by 1. With the effect or brightness control focused, the arrow keys adjust that setting. The color wheel also supports the mouse. |
| LED shortcuts | `x` opens six-digit `RRGGBB` entry, `c` copies the selected color to all three zones, `Space` toggles the lighting, and `r` applies the defaults. `a`, or `Enter` outside the Presets panel, applies LED settings. |
| Presets (`Tanımlar`) | `1`–`9` applies the corresponding preset. In the panel, `↑` / `↓` navigates and `Enter` applies the selected preset or adds a new one. `s` saves, `n` renames, and `Del` or `d` starts deletion. Press the same key again to confirm. |

### Command line and saved state

For commands that access hardware, append the command to `sudo linuxcalibur-control-center`. If you built the program in the repository, use `./target/release/linuxcalibur-control-center` as the executable path.

- `status` — shows CPU and GPU temperatures and fan speeds.
- `led --zone kbd --color FF0000 --level 2 --effect 1` — sets all three keyboard zones to static red. `--zone` accepts `kbd`, `all`, `bias`, `logo`, or `3`–`8`. Use six hexadecimal digits for the color. Brightness levels are `0`–`2` and effect codes are `0` (off), `1` (static), `3` (breathing), `6` (color cycle), and `7` (dynamic light).
- `mode ofis`, `mode oyun`, `mode performans` — applies and saves the corresponding power mode.
- `preset list` — lists presets. `preset apply 1` or `preset apply "Tanım 1"` applies a preset by number or name.
- `apply` — reapplies the saved LED settings and power mode when present.
- `help`, `--help`, `-h` — shows command-line help.

LED settings are stored in `state`, the last applied power mode in `power`, and custom presets in `presets`. The default state directory is `/var/lib/linuxcalibur-control-center` for root and `$XDG_STATE_HOME/linuxcalibur-control-center` or `~/.local/state/linuxcalibur-control-center` for other users. A non-empty `EXCALIBUR_STATE_DIR` overrides this location.

### Restoring settings at boot

The systemd service restores saved LED settings and power mode after kernel modules load. On Arch Linux, the configuration shipped by `acpi_call-dkms` loads the `acpi_call` module at boot. The service runs when either the `state` or the `power` file exists in the default root state directory.

If you installed the package, the program and the unit are already in place: apply your settings with `sudo linuxcalibur-control-center`, then run `sudo systemctl enable --now linuxcalibur-control-center.service`. To remove it, `disable --now` the service and run `sudo pacman -R linuxcalibur-control-center`. If you previously installed from source, run the removal commands below before installing the package.

To install from source, run these commands from the repository root. The last command rewrites the unit's `ExecStart` path to use `/usr/local/bin` for this installation.

```sh
cargo build --release
sudo install -Dm755 target/release/linuxcalibur-control-center /usr/local/bin/linuxcalibur-control-center
sed 's|^ExecStart=/usr/bin/|ExecStart=/usr/local/bin/|' packaging/linuxcalibur-control-center.service \
  | sudo tee /etc/systemd/system/linuxcalibur-control-center.service >/dev/null
```

To save the LED settings and power mode you want restored, first open the TUI with `sudo /usr/local/bin/linuxcalibur-control-center` and apply each at least once. Then enable the service and run it immediately.

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now linuxcalibur-control-center.service
```

Use these commands to check the service status and logs for the current boot. The oneshot service may show `inactive (dead)` after a successful run. With no saved settings the service is skipped and also shows `inactive (dead)`.

```sh
systemctl status linuxcalibur-control-center.service
sudo journalctl -b -u linuxcalibur-control-center.service
```

To remove the service and the program, run these commands. Saved settings stay in `/var/lib/linuxcalibur-control-center`; delete that directory too if you do not want them.

```sh
sudo systemctl disable --now linuxcalibur-control-center.service
sudo rm /etc/systemd/system/linuxcalibur-control-center.service
sudo rm /usr/local/bin/linuxcalibur-control-center
sudo systemctl daemon-reload
```

### Trying it without hardware

`EXCALIBUR_FAKE=1` selects the in-memory backend. It needs no ACPI access, root privileges, or kernel module. Temperatures and fan speeds are simulated. The application reads CPU load and frequency and RAM and disk usage from the host system. The TUI and commands that use saved state require a non-empty `EXCALIBUR_STATE_DIR`. `status` and the help commands work without a state directory.

```sh
EXCALIBUR_FAKE=1 ./target/release/linuxcalibur-control-center status
demo_state_dir=$(mktemp -d)
EXCALIBUR_FAKE=1 EXCALIBUR_STATE_DIR="$demo_state_dir" EXCALIBUR_ICONS=ascii \
  ./target/release/linuxcalibur-control-center
```

### Known limitations and disclaimer

The radar chart values are illustrative estimates. The effect of Gaming mode has not been measured. While a keyboard setting is saved, writes to the `bias` and `logo` zones are not saved and are not restored at boot.

This project is unofficial and has no affiliation with Casper. It writes to firmware through ACPI. Use it at your own risk.

### Prior work

- [mert-kurttutan/cecc-linux](https://github.com/mert-kurttutan/cecc-linux)
- [aspidovss/open-uniwill-cc](https://github.com/aspidovss/open-uniwill-cc)
- [czyj1145/Q-Control](https://github.com/czyj1145/Q-Control)
- [betelqeyza/excalibur-wmi](https://github.com/betelqeyza/excalibur-wmi)
- [thekayrasari/excalibur](https://github.com/thekayrasari/excalibur)
- [soldsawn/ExcaliburReimagined](https://github.com/soldsawn/ExcaliburReimagined)

### License

[MIT](LICENSE)
