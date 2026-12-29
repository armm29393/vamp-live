//! The recorded click and the recorded English guide voice: whatever `assets/click` and `assets/voice` hold, taken in by
//! `build.rs`. The app does without them. The click then is one it makes itself, and the computer's own voice speaks.

// CLICK: accent, quarter, eighth, sixteenth
// VOICE: what is said, and the recording
include!(concat!(env!("OUT_DIR"), "/samples.rs"));
