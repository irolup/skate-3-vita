//! The player's own songs: MP3 files in a folder of the card, played as they are (no conversion, no pack).
//!
//! * [`library`]: the files of the folder and what each is called (its tags, else its file name).
//! * [`mp3`]: a file decoded frame by frame (minimp3).
//! * [`stream`]: a thread that keeps about 1.4 s decoded ahead of the audio thread.
pub mod library;
pub mod mp3;
pub mod stream;
