# Vamp Live

โปรแกรมเล่นมัลติแทร็กบนเวทีสำหรับ Mac และ Windows ใช้ฟรีและไม่ต้องต่อเน็ต

[เว็บไซต์](https://armm29393.github.io/vamp-live/) · [ดาวน์โหลด](https://github.com/armm29393/vamp-live/releases/latest) · [English](#english)

![จอเวทีตอนเล่นเพลง บอกว่าอยู่ Chorus 1 เหลืออีก 7 ห้อง และ Verse 2 มาต่อ](docs/img/stage.webp)

วนท่อนไว้จนกว่าวงจะพร้อม ข้ามท่อน หรือไปเพลงถัดไป ลงต้นห้องพอดีทุกครั้ง คลิกกับไกด์ดังแค่ในหูวง ส่วนคนดูได้ยินแต่ดนตรี อยากลองก่อนโหลด กดเล่นได้ที่[หน้าเว็บ](https://armm29393.github.io/vamp-live/)

## ทำอะไรได้

- นำเข้าไฟล์ stem (WAV, AIFF, MP3, M4A, FLAC, OGG) หรือโปรเจกต์ Ableton Live แล้วหาเทมโป ห้องแรก กับคีย์ให้จากเสียง
- จัดท่อนใหม่ เปลี่ยนคีย์ เปลี่ยนเทมโป โดยไม่แตะไฟล์ต้นฉบับ
- แยกช่องออกของคลิก ไกด์ แพด และเครื่องดนตรีแต่ละกลุ่ม
- คุมด้วยคีย์บอร์ด แป้นเหยียบ MIDI หรือมือถือใน Wi-Fi วงเดียวกัน
- ส่ง MIDI กับ SMPTE (LTC) ไปคุมไฟและเนื้อเพลง
- เช็กก่อนขึ้นเวทีว่าลืมอะไรไว้ แล้วล็อกการแก้ไขตลอดงาน

## ก่อนเอาไปใช้งานจริง

รุ่น 0.1 เป็นรุ่นทดลอง ทดสอบบน Mac แล้ว แต่ยังไม่ได้ลองกับของจริงสี่อย่างนี้

- คอม Windows
- แป้นเหยียบ MIDI
- มือถือผ่าน Wi-Fi ของสถานที่จัดงาน
- การดึงสายออดิโออินเทอร์เฟซออกกลางเพลง

ซ้อมด้วยเครื่องที่จะใช้จริงก่อน แล้วเตรียมแผนสำรองไว้ด้วย เจออะไรผิดปกติแจ้งได้ที่ [Issues](https://github.com/armm29393/vamp-live/issues)

## ติดตั้ง

โหลดจาก[หน้าดาวน์โหลด](https://github.com/armm29393/vamp-live/releases/latest) ใช้กับ macOS 11 ขึ้นไป หรือ Windows 10 กับ 11 แบบ 64 บิต

แอปยังไม่ได้ลงทะเบียนกับ Apple และ Microsoft เครื่องเลยถามก่อนเปิดครั้งแรก [วิธีเปิดทีละขั้น](https://armm29393.github.io/vamp-live/#install)อยู่ในหน้าเว็บ

## ปุ่มลัด

| ปุ่ม | ทำอะไร |
| --- | --- |
| Space | เล่นหรือหยุด |
| ← → | ท่อนก่อนหน้า ท่อนถัดไป |
| ↑ ↓ | เลือกเพลงก่อนหน้า เพลงถัดไป |
| Enter | ไปเพลงที่เลือกไว้ |
| 1 ถึง 9 และ 0 | เลือกเพลงที่ 1 ถึง 10 |
| L | วนท่อนนี้อีกรอบ |
| I | วนท่อนนี้จนกว่าจะสั่งหยุด |
| F | เฟดเสียงลงแล้วหยุด |
| Home | กลับต้นเพลง |
| P | เปิดปิดแพด |
| T | เคาะเทมโป |
| M | เปิดเมโทรนอม |

เปลี่ยนปุ่มหรือผูกกับแป้น MIDI ได้ใน ตั้งค่า > ปุ่มลัด

## สร้างเองจากโค้ด

ต้องมี [Rust](https://rustup.rs) กับเครื่องมือของแต่ละระบบ

- Mac: Xcode Command Line Tools (`xcode-select --install`)
- Windows: Visual Studio Build Tools ที่เลือก C++ ไว้ และ [LLVM](https://releases.llvm.org) ยังไม่เคยลองสร้างบน Windows ตัวติดตั้งที่แจกสร้างจาก Mac

```sh
cd app
cargo run                         # เปิดแอป
cargo test -- --skip monkey       # ทดสอบส่วนย่อย
cargo test monkey                 # ทดสอบโดยกดหน้าจอจริงแบบสุ่ม
./dist.sh                         # ทำตัวติดตั้งของ Mac และ Windows ไว้ใน dist/ ต้องทำบน Mac
```

แอปใช้เซ็ตลิสต์จริงในเครื่องเสมอ ถ้าอยากลองโดยไม่ให้แตะของจริง ให้ตั้ง `LIVESTEMS_DATA` เป็นโฟลเดอร์ว่าง เช่น `LIVESTEMS_DATA=/tmp/vamp cargo run` คำว่า LiveStems ที่เห็นในโค้ดคือชื่อเดิมของแอป

| โฟลเดอร์ | มีอะไร |
| --- | --- |
| `app/src/sound` | ตัวเล่นเพลง การ์ดเสียง และเสียงที่แอปทำเอง |
| `app/src/app` | ส่วนที่เชื่อมทุกอย่างเข้าด้วยกัน และคุมงานต่อเมื่อหน้าต่างพัง |
| `app/src/screen` | ทุกอย่างที่เห็นและกดได้ |
| `app/src/library` | การนำเข้าเพลง |
| `app/src/system` | MIDI รีโมต และเรื่องเฉพาะของแต่ละระบบ |
| `app/lang` | คำแปล เพิ่มภาษาใหม่ได้ด้วยไฟล์เดียว ดู[วิธีแปล](app/lang/README.md) |
| `docs` | หน้าเว็บ |

## ของที่คนอื่นทำไว้

ฟอนต์ในแอปคือ Noto Sans Thai และฟอนต์ในหน้าเว็บคือ Bai Jamjuree ทั้งคู่ใช้ตาม SIL Open Font License ส่วนไลบรารีทั้งหมดกับสัญญาอนุญาตของแต่ละตัวอยู่ในไฟล์ `Licences.txt` ที่มากับตัวติดตั้ง

Vamp Live ไม่เกี่ยวข้องกับ MultiTracks, Ableton, Apple หรือ Microsoft ชื่อเหล่านี้เป็นเครื่องหมายการค้าของแต่ละเจ้าของ

---

## English

A free app for playing multitracks on stage, from a Mac or a Windows computer. It works offline.

[Website](https://armm29393.github.io/vamp-live/en/) · [Download](https://github.com/armm29393/vamp-live/releases/latest)

Loop a section until the band is ready, skip one, or go to the next song. Every change lands on the downbeat. Click and guide stay in the band's ears, and the audience hears only music. You can play with the stage screen on the [website](https://armm29393.github.io/vamp-live/en/) before you download anything.

### What it does

- Imports stems (WAV, AIFF, MP3, M4A, FLAC, OGG) and Ableton Live projects, and finds the tempo, the first bar and the key from the sound
- Rearranges sections and changes key and tempo without touching your files
- Sends the click, the guide, the pads and each group of instruments to outputs of their own
- Takes orders from the keyboard, MIDI pedals and phones on the same Wi-Fi
- Sends MIDI and SMPTE (LTC) to run lights and lyrics
- Checks before a show what you forgot, then locks all editing

### Before you use it at a show

0.1 is a trial version. It was tested on a Mac, but not yet on a real Windows computer, with a real MIDI pedal, with phones on a venue's Wi-Fi, or by pulling the cable of an audio interface in the middle of a song. Rehearse on the computer you will use, and have a plan B. Please report what goes wrong under [Issues](https://github.com/armm29393/vamp-live/issues).

The app isn't registered with Apple or Microsoft yet, so your computer asks before it opens the first time. The [website](https://armm29393.github.io/vamp-live/en/#install) shows what to press.

### Shortcuts

| Key | What it does |
| --- | --- |
| Space | Play or stop |
| ← → | Previous or next section |
| ↑ ↓ | Pick the previous or next song |
| Enter | Go to the song you picked |
| 1 to 9, and 0 | Pick song 1 to 10 |
| L | This section once more |
| I | Loop this section until told otherwise |
| F | Fade out and stop |
| Home | Back to the start of the song |
| P | Pads on or off |
| T | Tap the tempo |
| M | Metronome |

Change them, or assign MIDI pedals, in Settings > Controls.

### Building it

You need [Rust](https://rustup.rs), and the tools of your system:

- Mac: the Xcode Command Line Tools (`xcode-select --install`)
- Windows: the Visual Studio Build Tools with C++, and [LLVM](https://releases.llvm.org). Building there hasn't been tried yet, as the Windows version is made on a Mac

Then, in `app/`:

```sh
cargo run                         # opens the app
cargo test -- --skip monkey       # unit tests
cargo test monkey                 # tests that press the real screen, at random too
./dist.sh                         # installers for Mac and Windows in dist/, made on a Mac
```

The app always uses the setlists on your computer. To leave them alone, give it an empty folder: `LIVESTEMS_DATA=/tmp/vamp cargo run`. LiveStems, which you will meet in the code, is what the app was called at first.

Translations are welcome: one file adds a language, and [app/lang/README.md](app/lang/README.md) says how.

### Made by others

The typefaces are Noto Sans Thai in the app and Bai Jamjuree on the website, both under the SIL Open Font License. All libraries and their licences are listed in `Licences.txt`, which comes with the installers.

Vamp Live has nothing to do with MultiTracks, Ableton, Apple or Microsoft. Their names are trademarks of their owners.
