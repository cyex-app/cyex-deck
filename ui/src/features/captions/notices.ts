// Captions pass 7: who made what the captions are built from. From the licence review of
// 2026/12/22; every model the app offers and the shared runtime has an entry (notices.test.ts).

export interface Notice {
  /** The models' ids in crates/captions/host-manifest.json; `shared`: comes with every model. */
  id: string;
  use: string;
  name: string;
  author: string;
  licence: string;
  licenceUrl: string;
  source: string;
  /** What is different from the original, where the files aren't it. */
  changed?: string;
  note?: string;
}

const APACHE = { licence: 'Apache License 2.0', licenceUrl: 'https://www.apache.org/licenses/LICENSE-2.0' };
const MIT = 'MIT License';
const LEAN = 'ONNX export by k2-fsa, int8, re-packed by us, position tables shortened.';
const OPUS = 'Converted to a compact format and re-ordered for this app.';
const TEACHER = 'Teacher models: OPUS-MT and Tatoeba-MT by Helsinki-NLP, CC BY 4.0.';

export const notices: Notice[] = [
  {
    id: 'en-fastconformer-480', use: 'English captions', name: 'STT En FastConformer Hybrid Large Streaming 480 ms', author: 'NVIDIA',
    licence: 'NVIDIA Technology Access Terms', licenceUrl: 'https://assets.ngc.nvidia.com/products/api-catalog/legal/NVIDIA_Technology_Access_TOU.pdf',
    source: 'https://catalog.ngc.nvidia.com/orgs/nvidia/teams/nemo/models/stt_en_fastconformer_hybrid_large_streaming_480ms',
    changed: LEAN, note: 'Test builds only.',
  },
  {
    id: 'es-fastconformer-1424', use: 'Spanish captions', name: 'STT Es FastConformer Hybrid Large P&C', author: 'NVIDIA',
    licence: 'CC BY 4.0', licenceUrl: 'https://creativecommons.org/licenses/by/4.0/',
    source: 'https://huggingface.co/nvidia/stt_es_fastconformer_hybrid_large_pc', changed: LEAN,
  },
  {
    id: 'fr-zipformer-2023-04-14', use: 'French captions', name: 'Streaming Zipformer (icefall)', author: 'shaojieli', ...APACHE,
    source: 'https://huggingface.co/shaojieli/icefall-asr-commonvoice-fr-pruned-transducer-stateless7-streaming-2023-04-02', changed: LEAN,
    note: 'Trained on LibriSpeech (CC BY 4.0) and Common Voice 12 (CC0).',
  },
  {
    id: 'nemotron-3.5-560', use: 'High accuracy captions', name: 'Nemotron 3.5 ASR Streaming 0.6B', author: 'NVIDIA',
    licence: 'OpenMDW License 1.1', licenceUrl: 'https://openmdw.ai/license/1-1/',
    source: 'https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b', changed: 'ONNX export and int8 by k2-fsa.',
  },
  {
    id: 'spa-eng', use: 'Spanish to English', name: 'OPUS-MT tiny spa-eng', author: 'Helsinki-NLP, University of Helsinki', ...APACHE,
    source: 'https://huggingface.co/Helsinki-NLP/opus-mt_tiny_spa-eng', changed: OPUS, note: TEACHER,
  },
  {
    id: 'fra-eng', use: 'French to English', name: 'OPUS-MT tiny fra-eng', author: 'Helsinki-NLP, University of Helsinki', ...APACHE,
    source: 'https://huggingface.co/Helsinki-NLP/opus-mt_tiny_fra-eng', changed: OPUS, note: TEACHER,
  },
  {
    id: 'shared', use: 'Runs the speech models', name: 'sherpa-onnx', author: 'the k2-fsa project', ...APACHE,
    source: 'https://github.com/k2-fsa/sherpa-onnx',
  },
  {
    id: 'shared', use: 'Runs the speech models', name: 'ONNX Runtime', author: 'Microsoft Corporation',
    licence: MIT, licenceUrl: 'https://github.com/microsoft/onnxruntime/blob/v1.28.2/LICENSE', source: 'https://github.com/microsoft/onnxruntime',
    note: 'Copyright (c) Microsoft Corporation.',
  },
  {
    id: 'shared', use: 'Hears when someone speaks', name: 'Silero VAD', author: 'Silero Team',
    licence: MIT, licenceUrl: 'https://github.com/snakers4/silero-vad/blob/master/LICENSE', source: 'https://github.com/snakers4/silero-vad',
    note: 'Copyright (c) 2020-present Silero Team.',
  },
];

/** The notices for what this build offers. */
export const noticesFor = (offered: string[]) => notices.filter((n) => n.id === 'shared' || offered.includes(n.id));
