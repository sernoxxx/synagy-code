//! Dynamic FFI bindings for `libsherpa-onnx-c-api` (v2.0.4 ABI).
//!
//! Loaded at runtime from the downloaded voice directory so the main binary stays small and needs no C++ build tools.

use std::ffi::{c_char, c_float, c_int, c_void, CStr, CString};
use std::path::Path;
use std::sync::Arc;

pub const LIB_API: &str = if cfg!(windows) {
    "sherpa-onnx-c-api.dll"
} else if cfg!(target_os = "macos") {
    "libsherpa-onnx-c-api.dylib"
} else {
    "libsherpa-onnx-c-api.so"
};

pub const LIB_ORT: &str = if cfg!(windows) {
    "onnxruntime.dll"
} else if cfg!(target_os = "macos") {
    "libonnxruntime.dylib"
} else {
    "libonnxruntime.so"
};

// ── C ABI structs (exact layout of sherpa-onnx v2.0.4 c-api.h) ──

#[repr(C)]
#[derive(Clone, Copy)]
struct FeatureConfig {
    sample_rate: i32,
    feature_dim: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineTransducerModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    joiner: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SingleModel {
    model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineWhisperModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    task: *const c_char,
    tail_paddings: i32,
    enable_token_timestamps: i32,
    enable_segment_timestamps: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineSenseVoiceModelConfig {
    model: *const c_char,
    language: *const c_char,
    use_itn: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineMoonshineModelConfig {
    preprocessor: *const c_char,
    encoder: *const c_char,
    uncached_decoder: *const c_char,
    cached_decoder: *const c_char,
    merged_decoder: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineFireRedAsrModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineCanaryModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    src_lang: *const c_char,
    tgt_lang: *const c_char,
    use_pnc: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineFunASRNanoModelConfig {
    encoder_adaptor: *const c_char,
    llm: *const c_char,
    embedding: *const c_char,
    tokenizer: *const c_char,
    system_prompt: *const c_char,
    user_prompt: *const c_char,
    max_new_tokens: i32,
    temperature: c_float,
    top_p: c_float,
    seed: i32,
    language: *const c_char,
    itn: i32,
    hotwords: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineQwen3ASRModelConfig {
    conv_frontend: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    tokenizer: *const c_char,
    max_total_len: i32,
    max_new_tokens: i32,
    temperature: c_float,
    top_p: c_float,
    seed: i32,
    hotwords: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineCohereTranscribeModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    use_punct: i32,
    use_itn: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineModelConfig {
    transducer: OfflineTransducerModelConfig,
    paraformer: SingleModel,
    nemo_ctc: SingleModel,
    whisper: OfflineWhisperModelConfig,
    tdnn: SingleModel,
    tokens: *const c_char,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    model_type: *const c_char,
    modeling_unit: *const c_char,
    bpe_vocab: *const c_char,
    telespeech_ctc: *const c_char,
    sense_voice: OfflineSenseVoiceModelConfig,
    moonshine: OfflineMoonshineModelConfig,
    fire_red_asr: OfflineFireRedAsrModelConfig,
    dolphin: SingleModel,
    zipformer_ctc: SingleModel,
    canary: OfflineCanaryModelConfig,
    wenet_ctc: SingleModel,
    omnilingual: SingleModel,
    medasr: SingleModel,
    funasr_nano: OfflineFunASRNanoModelConfig,
    fire_red_asr_ctc: SingleModel,
    qwen3_asr: OfflineQwen3ASRModelConfig,
    cohere_transcribe: OfflineCohereTranscribeModelConfig,
    w2v_bert_ctc: SingleModel,
    kaldi: SingleModel,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineLMConfig {
    model: *const c_char,
    scale: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HomophoneReplacerConfig {
    dict_dir: *const c_char,
    lexicon: *const c_char,
    rule_fsts: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineCtcFstDecoderConfig {
    graph: *const c_char,
    max_active: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OfflineRecognizerConfig {
    feat_config: FeatureConfig,
    model_config: OfflineModelConfig,
    lm_config: OfflineLMConfig,
    decoding_method: *const c_char,
    max_active_paths: i32,
    hotwords_file: *const c_char,
    hotwords_score: c_float,
    rule_fsts: *const c_char,
    rule_fars: *const c_char,
    blank_penalty: c_float,
    hr: HomophoneReplacerConfig,
    ctc_fst_decoder_config: OfflineCtcFstDecoderConfig,
}

#[repr(C)]
struct OfflineRecognizerResult {
    text: *const c_char,
    timestamps: *mut c_float,
    count: i32,
    tokens: *const c_char,
    tokens_arr: *const *const c_char,
    json: *const c_char,
    lang: *const c_char,
    emotion: *const c_char,
    event: *const c_char,
    durations: *mut c_float,
    ys_log_probs: *mut c_float,
    segment_timestamps: *const c_float,
    segment_durations: *const c_float,
    segment_texts: *const c_char,
    segment_texts_arr: *const *const c_char,
    segment_count: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SileroVadModelConfig {
    model: *const c_char,
    threshold: c_float,
    min_silence_duration: c_float,
    min_speech_duration: c_float,
    window_size: i32,
    max_speech_duration: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TenVadModelConfig {
    model: *const c_char,
    threshold: c_float,
    min_silence_duration: c_float,
    min_speech_duration: c_float,
    window_size: i32,
    max_speech_duration: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VadModelConfig {
    silero_vad: SileroVadModelConfig,
    sample_rate: i32,
    num_threads: i32,
    provider: *const c_char,
    debug: i32,
    ten_vad: TenVadModelConfig,
}

#[repr(C)]
struct SpeechSegment {
    start: i64,
    samples: *mut c_float,
    n: i32,
}

enum RawRecognizer {}
enum RawStream {}
enum RawVad {}

type FnCreateRec = unsafe extern "C" fn(*const OfflineRecognizerConfig) -> *const RawRecognizer;
type FnDestroyRec = unsafe extern "C" fn(*const RawRecognizer);
type FnCreateStream = unsafe extern "C" fn(*const RawRecognizer) -> *const RawStream;
type FnDestroyStream = unsafe extern "C" fn(*const RawStream);
type FnAcceptOffline = unsafe extern "C" fn(*const RawStream, i32, *const c_float, i32);
type FnDecodeOffline = unsafe extern "C" fn(*const RawRecognizer, *const RawStream);
type FnGetResult = unsafe extern "C" fn(*const RawStream) -> *const OfflineRecognizerResult;
type FnDestroyResult = unsafe extern "C" fn(*const OfflineRecognizerResult);

type FnCreateVad = unsafe extern "C" fn(*const VadModelConfig, c_float) -> *const RawVad;
type FnDestroyVad = unsafe extern "C" fn(*const RawVad);
type FnVadAccept = unsafe extern "C" fn(*const RawVad, *const c_float, i32);
type FnVadEmpty = unsafe extern "C" fn(*const RawVad) -> c_int;
type FnVadDetected = unsafe extern "C" fn(*const RawVad) -> c_int;
type FnVadPop = unsafe extern "C" fn(*const RawVad);
type FnVadFront = unsafe extern "C" fn(*const RawVad) -> *const SpeechSegment;
type FnDestroySeg = unsafe extern "C" fn(*const SpeechSegment);
type FnVadReset = unsafe extern "C" fn(*const RawVad);
type FnVadFlush = unsafe extern "C" fn(*const RawVad);

// ── Dynamic library loader ──

#[cfg(unix)]
struct Handle(*mut c_void);
#[cfg(windows)]
struct Handle(isize);

unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

#[cfg(unix)]
impl Handle {
    fn open(path: &Path) -> Result<Self, String> {
        let c = cstr_path(path)?;
        let h = unsafe { libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if h.is_null() {
            let err = unsafe {
                let p = libc::dlerror();
                if p.is_null() { "dlopen failed".into() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
            };
            return Err(err);
        }
        Ok(Self(h))
    }
    unsafe fn sym<T>(&self, name: &[u8]) -> Result<T, String> {
        let p = libc::dlsym(self.0, name.as_ptr().cast());
        if p.is_null() {
            return Err(format!("missing symbol {}", String::from_utf8_lossy(name)));
        }
        Ok(std::mem::transmute_copy(&p))
    }
}
#[cfg(unix)]
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { libc::dlclose(self.0) };
        }
    }
}

#[cfg(windows)]
impl Handle {
    fn open(path: &Path) -> Result<Self, String> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR};
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let h = unsafe { LoadLibraryExW(wide.as_ptr(), 0, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) };
        if h == 0 {
            return Err(format!("LoadLibraryExW failed ({})", std::io::Error::last_os_error()));
        }
        Ok(Self(h))
    }
    unsafe fn sym<T>(&self, name: &[u8]) -> Result<T, String> {
        use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
        let p = GetProcAddress(self.0, name.as_ptr());
        let Some(p) = p else {
            return Err(format!("missing symbol {}", String::from_utf8_lossy(name)));
        };
        Ok(std::mem::transmute_copy(&p))
    }
}
#[cfg(windows)]
impl Drop for Handle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { windows_sys::Win32::System::LibraryLoader::FreeLibrary(self.0) };
        }
    }
}

fn cstr_path(p: &Path) -> Result<CString, String> {
    let s = p.to_str().ok_or_else(|| format!("non-UTF8 path: {}", p.display()))?;
    CString::new(s).map_err(|e| e.to_string())
}

// ── Loaded C-API table ──

pub struct Lib {
    // Keep onnxruntime loaded first on platforms where the loader needs it resident.
    _ort: Option<Handle>,
    _api: Handle,
    create_rec: FnCreateRec,
    destroy_rec: FnDestroyRec,
    create_stream: FnCreateStream,
    destroy_stream: FnDestroyStream,
    accept_offline: FnAcceptOffline,
    decode_offline: FnDecodeOffline,
    get_result: FnGetResult,
    destroy_result: FnDestroyResult,
    create_vad: FnCreateVad,
    destroy_vad: FnDestroyVad,
    vad_accept: FnVadAccept,
    vad_empty: FnVadEmpty,
    vad_detected: FnVadDetected,
    vad_pop: FnVadPop,
    vad_front: FnVadFront,
    destroy_seg: FnDestroySeg,
    vad_reset: FnVadReset,
    vad_flush: FnVadFlush,
}

impl Lib {
    pub fn load(dir: &Path) -> Result<Arc<Self>, String> {
        let ort = Handle::open(&dir.join(LIB_ORT)).ok();
        let api = Handle::open(&dir.join(LIB_API))?;
        unsafe {
            Ok(Arc::new(Self {
                _ort: ort,
                create_rec: api.sym(b"SherpaOnnxCreateOfflineRecognizer\0")?,
                destroy_rec: api.sym(b"SherpaOnnxDestroyOfflineRecognizer\0")?,
                create_stream: api.sym(b"SherpaOnnxCreateOfflineStream\0")?,
                destroy_stream: api.sym(b"SherpaOnnxDestroyOfflineStream\0")?,
                accept_offline: api.sym(b"SherpaOnnxAcceptWaveformOffline\0")?,
                decode_offline: api.sym(b"SherpaOnnxDecodeOfflineStream\0")?,
                get_result: api.sym(b"SherpaOnnxGetOfflineStreamResult\0")?,
                destroy_result: api.sym(b"SherpaOnnxDestroyOfflineRecognizerResult\0")?,
                create_vad: api.sym(b"SherpaOnnxCreateVoiceActivityDetector\0")?,
                destroy_vad: api.sym(b"SherpaOnnxDestroyVoiceActivityDetector\0")?,
                vad_accept: api.sym(b"SherpaOnnxVoiceActivityDetectorAcceptWaveform\0")?,
                vad_empty: api.sym(b"SherpaOnnxVoiceActivityDetectorEmpty\0")?,
                vad_detected: api.sym(b"SherpaOnnxVoiceActivityDetectorDetected\0")?,
                vad_pop: api.sym(b"SherpaOnnxVoiceActivityDetectorPop\0")?,
                vad_front: api.sym(b"SherpaOnnxVoiceActivityDetectorFront\0")?,
                destroy_seg: api.sym(b"SherpaOnnxDestroySpeechSegment\0")?,
                vad_reset: api.sym(b"SherpaOnnxVoiceActivityDetectorReset\0")?,
                vad_flush: api.sym(b"SherpaOnnxVoiceActivityDetectorFlush\0")?,
                _api: api,
            }))
        }
    }
}

// ── Safe RAII wrappers ──

pub struct Recognizer {
    lib: Arc<Lib>,
    raw: *const RawRecognizer,
}

unsafe impl Send for Recognizer {}

impl Recognizer {
    pub fn parakeet(lib: Arc<Lib>, dir: &Path, threads: i32) -> Result<Self, String> {
        let encoder = cstr_path(&dir.join("encoder.int8.onnx"))?;
        let decoder = cstr_path(&dir.join("decoder.int8.onnx"))?;
        let joiner = cstr_path(&dir.join("joiner.int8.onnx"))?;
        let tokens = cstr_path(&dir.join("tokens.txt"))?;
        let provider = CString::new("cpu").unwrap();
        let model_type = CString::new("nemo_transducer").unwrap();
        let decoding = CString::new("greedy_search").unwrap();

        let mut cfg: OfflineRecognizerConfig = unsafe { std::mem::zeroed() };
        cfg.feat_config.sample_rate = 16_000;
        cfg.feat_config.feature_dim = 80;
        cfg.model_config.transducer.encoder = encoder.as_ptr();
        cfg.model_config.transducer.decoder = decoder.as_ptr();
        cfg.model_config.transducer.joiner = joiner.as_ptr();
        cfg.model_config.tokens = tokens.as_ptr();
        cfg.model_config.num_threads = threads;
        cfg.model_config.provider = provider.as_ptr();
        cfg.model_config.model_type = model_type.as_ptr();
        cfg.decoding_method = decoding.as_ptr();

        let raw = unsafe { (lib.create_rec)(&cfg) };
        if raw.is_null() {
            return Err("Parakeet recognizer init failed".into());
        }
        Ok(Self { lib, raw })
    }

    pub fn transcribe(&self, samples: &[f32]) -> String {
        if samples.is_empty() {
            return String::new();
        }
        unsafe {
            let stream = (self.lib.create_stream)(self.raw);
            if stream.is_null() {
                return String::new();
            }
            (self.lib.accept_offline)(stream, 16_000, samples.as_ptr(), samples.len() as i32);
            (self.lib.decode_offline)(self.raw, stream);
            let res = (self.lib.get_result)(stream);
            let text = if !res.is_null() && !(*res).text.is_null() {
                CStr::from_ptr((*res).text).to_string_lossy().trim().replace("<unk>", "ς")
            } else {
                String::new()
            };
            if !res.is_null() {
                (self.lib.destroy_result)(res);
            }
            (self.lib.destroy_stream)(stream);
            text
        }
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { (self.lib.destroy_rec)(self.raw) };
        }
    }
}

pub struct Vad {
    lib: Arc<Lib>,
    raw: *const RawVad,
}

unsafe impl Send for Vad {}

impl Vad {
    /// TEN VAD (16 ms window = 256 samples at 16 kHz, FP32 `ten-vad.onnx`).
    pub fn ten(lib: Arc<Lib>, model: &Path, threshold: f32, min_silence: f32, min_speech: f32, max_speech: f32, buffer_secs: f32) -> Result<Self, String> {
        let model_c = cstr_path(model)?;
        let provider = CString::new("cpu").unwrap();
        let mut cfg: VadModelConfig = unsafe { std::mem::zeroed() };
        cfg.sample_rate = 16_000;
        cfg.num_threads = 1;
        cfg.provider = provider.as_ptr();
        cfg.ten_vad.model = model_c.as_ptr();
        cfg.ten_vad.threshold = threshold;
        cfg.ten_vad.min_silence_duration = min_silence;
        cfg.ten_vad.min_speech_duration = min_speech;
        cfg.ten_vad.window_size = 256;
        cfg.ten_vad.max_speech_duration = max_speech;

        let raw = unsafe { (lib.create_vad)(&cfg, buffer_secs) };
        if raw.is_null() {
            return Err("TEN VAD init failed".into());
        }
        Ok(Self { lib, raw })
    }

    pub fn accept(&mut self, samples: &[f32]) {
        if !samples.is_empty() {
            unsafe { (self.lib.vad_accept)(self.raw, samples.as_ptr(), samples.len() as i32) };
        }
    }

    pub fn detected(&self) -> bool {
        unsafe { (self.lib.vad_detected)(self.raw) != 0 }
    }

    pub fn flush(&mut self) {
        unsafe { (self.lib.vad_flush)(self.raw) };
    }

    pub fn reset(&mut self) {
        unsafe { (self.lib.vad_reset)(self.raw) };
    }

    pub fn pop_segments(&mut self) -> Vec<Vec<f32>> {
        let mut out = vec![];
        unsafe {
            while (self.lib.vad_empty)(self.raw) == 0 {
                let seg = (self.lib.vad_front)(self.raw);
                if !seg.is_null() {
                    if !(*seg).samples.is_null() && (*seg).n > 0 {
                        let slice = std::slice::from_raw_parts((*seg).samples, (*seg).n as usize);
                        out.push(slice.to_vec());
                    }
                    (self.lib.destroy_seg)(seg);
                }
                (self.lib.vad_pop)(self.raw);
            }
        }
        out
    }
}

impl Drop for Vad {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { (self.lib.destroy_vad)(self.raw) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// Matches sherpa-onnx v2.0.4 c-api.h on 64-bit targets.
    #[test]
    fn abi_layout_matches_v2_0_4() {
        assert_eq!(size_of::<OfflineRecognizerConfig>(), 640);
        assert_eq!(offset_of!(OfflineRecognizerConfig, model_config), 8);
        assert_eq!(offset_of!(OfflineRecognizerConfig, lm_config), 528);
        assert_eq!(offset_of!(OfflineRecognizerConfig, decoding_method), 544);
        assert_eq!(offset_of!(OfflineRecognizerConfig, hr), 600);
        assert_eq!(offset_of!(OfflineRecognizerConfig, ctc_fst_decoder_config), 624);

        assert_eq!(size_of::<OfflineModelConfig>(), 520);
        assert_eq!(offset_of!(OfflineModelConfig, tokens), 96);
        assert_eq!(offset_of!(OfflineModelConfig, num_threads), 104);
        assert_eq!(offset_of!(OfflineModelConfig, provider), 112);
        assert_eq!(offset_of!(OfflineModelConfig, model_type), 120);
        assert_eq!(offset_of!(OfflineModelConfig, kaldi), 512);

        assert_eq!(size_of::<VadModelConfig>(), 88);
        assert_eq!(offset_of!(VadModelConfig, sample_rate), 32);
        assert_eq!(offset_of!(VadModelConfig, provider), 40);
        assert_eq!(offset_of!(VadModelConfig, ten_vad), 56);
        assert_eq!(size_of::<TenVadModelConfig>(), 32);

        assert_eq!(size_of::<SpeechSegment>(), 24);
        assert_eq!(offset_of!(SpeechSegment, samples), 8);
        assert_eq!(offset_of!(SpeechSegment, n), 16);
        assert_eq!(size_of::<OfflineRecognizerResult>(), 128);
    }
}
