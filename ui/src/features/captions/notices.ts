// Captions pass 7: who made what the captions are built from. From the licence review of
// 2026/12/22; every model the app offers and the shared runtime has an entry (notices.test.ts).
// The full licence texts are files in ui/public/licences: the app shows them offline and puts them
// beside the downloaded models (app/src/captions/texts.rs).

export interface Notice {
  /** The models' ids in crates/captions/host-manifest.json; `shared`: comes with every model;
   *  `app`: comes with the app on Windows (app/installer/vc-runtime.ps1), not with the models. */
  id: string;
  use: string;
  name: string;
  author: string;
  licence: string;
  licenceUrl: string;
  /** The licence's full text in ui/public/licences. */
  text: string;
  /** What else belongs to it, there too. */
  more?: { label: string; text: string };
  source: string;
  /** A second page to credit. */
  also?: { label: string; url: string };
  /** What is different from the original, where the files aren't it. */
  changed?: string;
  note?: string;
}

const APACHE = { licence: 'Apache License 2.0', licenceUrl: 'https://www.apache.org/licenses/LICENSE-2.0', text: 'Apache-2.0.txt' };
const CC_BY = { licence: 'CC BY 4.0', licenceUrl: 'https://creativecommons.org/licenses/by/4.0/', text: 'CC-BY-4.0.txt' };
const MIT = 'MIT License';
const TINY = {
  author: 'Telegram', licence: 'GNU GPL, version 3 or later', licenceUrl: 'https://www.gnu.org/licenses/gpl-3.0.html', text: 'GPL-3.0.txt',
  source: 'https://huggingface.co/TelegramMessenger/TinyASR', changed: 'Unpacked. The program that runs it is part of the app’s source, with small changes.',
  also: { label: 'Its program', url: 'https://github.com/dkaraush/tinyasr' },
  more: { label: 'Silero VAD, its speech detector (MIT)', text: 'silero-vad.txt' },
  note: 'Trained mainly on YODAS v3: YouTube videos under Creative Commons Attribution.',
};
const OPUS = 'Converted to a compact format and re-ordered for this app.';
const teacher = (family: string, name: string) => ({
  note: `Learned from the ${family} model ${name} by Helsinki-NLP, CC BY 4.0.`,
  also: { label: 'Teacher model', url: 'https://github.com/Helsinki-NLP/Opus-MT' },
  more: { label: 'CC BY 4.0', text: 'CC-BY-4.0.txt' },
});

export const notices: Notice[] = [
  { id: 'tiny-en-es-it-pt', use: 'English, Spanish and Italian captions', name: 'TinyASR en-es-it-pt', ...TINY },
  { id: 'tiny-fr-de', use: 'French and German captions', name: 'TinyASR fr-de', ...TINY },
  { id: 'tiny-ko', use: 'Korean captions', name: 'TinyASR ko', ...TINY },
  {
    id: 'nemotron-3.5-560', use: 'High accuracy captions', name: 'Nemotron 3.5 ASR Streaming 0.6B', author: 'NVIDIA',
    licence: 'OpenMDW License 1.1', licenceUrl: 'https://openmdw.ai/license/1-1/', text: 'OpenMDW-1.1.txt',
    source: 'https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b', changed: 'ONNX export and int8 by k2-fsa.',
  },
  {
    id: 'spa-eng', use: 'Spanish to English', name: 'OPUS-MT tiny spa-eng', author: 'Helsinki-NLP, University of Helsinki', ...APACHE,
    source: 'https://huggingface.co/Helsinki-NLP/opus-mt_tiny_spa-eng', changed: OPUS, ...teacher('Tatoeba-MT', 'cat+oci+spa-eng'),
  },
  {
    id: 'fra-eng', use: 'French to English', name: 'OPUS-MT tiny fra-eng', author: 'Helsinki-NLP, University of Helsinki', ...APACHE,
    source: 'https://huggingface.co/Helsinki-NLP/opus-mt_tiny_fra-eng', changed: OPUS, ...teacher('OPUS-MT', 'fr-en'),
  },
  {
    id: 'deu-eng', use: 'German to English', name: 'OPUS-MT tiny deu-eng', author: 'Helsinki-NLP, University of Helsinki', ...APACHE,
    source: 'https://huggingface.co/Helsinki-NLP/opus-mt_tiny_deu-eng', changed: OPUS, ...teacher('OPUS-MT', 'de-en'),
  },
  {
    id: 'ita-eng', use: 'Italian to English', name: 'OPUS-MT tiny ita-eng', author: 'Helsinki-NLP, University of Helsinki', ...APACHE,
    source: 'https://huggingface.co/Helsinki-NLP/opus-mt_tiny_ita-eng', changed: OPUS, ...teacher('OPUS-MT', 'it-en'),
  },
  {
    id: 'shared', use: 'Runs the speech models', name: 'sherpa-onnx', author: 'the k2-fsa project', ...APACHE,
    source: 'https://github.com/k2-fsa/sherpa-onnx',
    more: { label: 'Libraries inside', text: 'sherpa-onnx.txt' },
  },
  {
    id: 'shared', use: 'Runs the speech models', name: 'ONNX Runtime', author: 'Microsoft Corporation',
    licence: MIT, licenceUrl: 'https://github.com/microsoft/onnxruntime/blob/v1.28.2/LICENSE', text: 'onnxruntime.txt', source: 'https://github.com/microsoft/onnxruntime',
    more: { label: 'Third-party notices', text: 'onnxruntime-third-party.txt' },
    note: 'Copyright (c) Microsoft Corporation.',
  },
  {
    id: 'shared', use: 'Hears when someone speaks', name: 'Silero VAD', author: 'Silero Team',
    licence: MIT, licenceUrl: 'https://github.com/snakers4/silero-vad/blob/master/LICENSE', text: 'silero-vad.txt', source: 'https://github.com/snakers4/silero-vad',
    note: 'Copyright (c) 2020-present Silero Team.',
  },
  {
    id: 'app', use: 'Lets the speech models start on every PC', name: 'Visual C++ Runtime', author: 'Microsoft Corporation',
    licence: 'Microsoft licence terms', licenceUrl: 'https://visualstudio.microsoft.com/license-terms/', text: 'vc-runtime.txt',
    source: 'https://learn.microsoft.com/visualstudio/releases/2026/redistribution', note: 'Windows only, unchanged.',
  },
];

const LEAD = `Live captions in cyex deck run on your computer with this component.
The original authors do not endorse the app or the changes. No warranty.
`;

/** `about-<id>.txt`, which goes out with the files: who made them, the licence and the changes. */
export function about(id: string): string {
  const parts = notices.filter((n) => n.id === id).map((n) =>
    [
      n.use,
      `  ${n.name}, by ${n.author}.`,
      `  ${n.licence}, ${n.licenceUrl} (full text: ${n.text})`,
      `  ${n.source}`,
      `  Changed: ${n.changed ?? 'nothing, these are the files as published.'}`,
      ...(n.note ? [`  ${n.note}`] : []),
      ...(n.also ? [`  ${n.also.label}: ${n.also.url}`] : []),
      ...(n.more ? [`  ${n.more.label}: ${n.more.text}`] : []),
    ].join('\n'),
  );
  return [LEAD, ...parts].join('\n').replace(/\n+$/, '') + '\n';
}

/** The one model that still runs in the shared runtime (V119-23). */
const RUNTIME = 'nemotron-3.5-560';
/** The notices for what this build offers. */
export const noticesFor = (offered: string[]) => notices.filter((n) => offered.includes(n.id === 'shared' ? RUNTIME : n.id));
