import { useState, useMemo, useCallback } from "react";
import {
  isEngineReady,
  morphStem,
  morphAnalyze,
  morphSplitCompound,
  morphGenerate,
  tt,
} from "../../lib/engine";
import { useLanguage } from "../../lib/i18n";
import { ToolHeader } from "../common/ToolHeader";
import { CopyButton } from "../common/CopyButton";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Tabs, TabsList, TabsTrigger, TabsContent } from "../ui/tabs";
import { Textarea } from "../ui/textarea";
import {
  AlertCircle,
  ArrowRight,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Layers,
  Loader2,
  Scissors,
  Sparkles,
  Sprout,
  X,
} from "lucide-react";

// ---------------------------------------------------------------------------
// Presets & Declarative Option Metadata (UI labels only; Rust owns rules)
// ---------------------------------------------------------------------------

export interface MorphWordExample {
  id: string;
  word: string;
  labelEn: string;
  labelTa: string;
}

export const MORPH_ANALYZE_EXAMPLES: readonly MorphWordExample[] = [
  { id: "padittaarkal", word: "படித்தார்கள்", labelEn: "படித்தார்கள் (verb)", labelTa: "படித்தார்கள் (வினை)" },
  { id: "marangalilum", word: "மரங்களிலும்", labelEn: "மரங்களிலும் (noun)", labelTa: "மரங்களிலும் (பெயர்)" },
  { id: "viittilumaa", word: "வீட்டிலுமா", labelEn: "வீட்டிலுமா (clitic chain)", labelTa: "வீட்டிலுமா (இடைச்சொல்)" },
  { id: "padikkalaamaa", word: "படிக்கலாமா", labelEn: "படிக்கலாமா (modal)", labelTa: "படிக்கலாமா (வியங்கோள்/வினா)" },
  { id: "vandaalum", word: "வந்தாலும்", labelEn: "வந்தாலும் (irregular)", labelTa: "வந்தாலும் (நிபந்தனை)" },
  { id: "theerntaan", word: "தீர்ந்தான்", labelEn: "தீர்ந்தான் (class 2)", labelTa: "தீர்ந்தான் (தன்வினை)" },
  { id: "umakku", word: "உமக்கு", labelEn: "உமக்கு (pronoun)", labelTa: "உமக்கு (மூவிடப்பெயர்)" },
];

export const MORPH_STEM_EXAMPLES: readonly MorphWordExample[] = [
  { id: "marangalilum", word: "மரங்களிலும்", labelEn: "மரங்களிலும்", labelTa: "மரங்களிலும்" },
  { id: "padittaarkal", word: "படித்தார்கள்", labelEn: "படித்தார்கள்", labelTa: "படித்தார்கள்" },
  { id: "viittiliruntu", word: "வீட்டிலிருந்து", labelEn: "வீட்டிலிருந்து", labelTa: "வீட்டிலிருந்து" },
  { id: "puttakattaittaan", word: "புத்தகத்தைத்தான்", labelEn: "புத்தகத்தைத்தான்", labelTa: "புத்தகத்தைத்தான்" },
  { id: "vandaalum", word: "வந்தாலும்", labelEn: "வந்தாலும்", labelTa: "வந்தாலும்" },
  { id: "atutaanee", word: "அதுதானே", labelEn: "அதுதானே", labelTa: "அதுதானே" },
];

export const MORPH_COMPOUND_EXAMPLES: readonly MorphWordExample[] = [
  { id: "malarkkottu", word: "மலர்க்கொத்து", labelEn: "மலர்க்கொத்து", labelTa: "மலர்க்கொத்து" },
  { id: "palkalaikazhagam", word: "பல்கலைக்கழகம்", labelEn: "பல்கலைக்கழகம்", labelTa: "பல்கலைக்கழகம்" },
  { id: "tamilnaattil", word: "தமிழ்நாட்டில்", labelEn: "தமிழ்நாட்டில் (inflected)", labelTa: "தமிழ்நாட்டில் (வேற்றுமை)" },
  { id: "senthamizh", word: "செந்தமிழ்", labelEn: "செந்தமிழ்", labelTa: "செந்தமிழ்" },
  { id: "kalladi", word: "கல்லடி", labelEn: "கல்லடி (fused)", labelTa: "கல்லடி (உயிர்மெய் இணைப்பு)" },
  { id: "porraamaraikkulam", word: "பொற்றாமரைக்குளம்", labelEn: "பொற்றாமரைக்குளம்", labelTa: "பொற்றாமரைக்குளம்" },
];

export interface MorphGeneratePreset {
  id: string;
  labelEn: string;
  labelTa: string;
  request: tt.MorphGenerateRequest;
}

export const MORPH_GENERATE_PRESETS: readonly MorphGeneratePreset[] = [
  {
    id: "noun_maram_plural_loc_um",
    labelEn: "மரம் → மரங்களிலும்",
    labelTa: "மரம் → மரங்களிலும்",
    request: {
      lemma: "மரம்",
      pos: "noun",
      profile: "senthamizh-v1",
      use_lexicon: true,
      features: {
        number: "plural",
        case: "locative",
        clitics: ["உம்"],
      },
    },
  },
  {
    id: "noun_viidu_ablative",
    labelEn: "வீடு → வீட்டிலிருந்து",
    labelTa: "வீடு → வீட்டிலிருந்து",
    request: {
      lemma: "வீடு",
      pos: "noun",
      profile: "senthamizh-v1",
      use_lexicon: true,
      features: {
        number: "singular",
        case: "ablative",
      },
    },
  },
  {
    id: "verb_padi_past_finite",
    labelEn: "படி → படித்தார்கள்",
    labelTa: "படி → படித்தார்கள்",
    request: {
      lemma: "படி",
      pos: "verb",
      verb_class: "class6",
      profile: "senthamizh-v1",
      use_lexicon: true,
      features: {
        construction: "simple_finite",
        tense: "past",
        polarity: "affirmative",
        mood: "finite",
        png: "third_pl_epicene",
      },
    },
  },
  {
    id: "verb_ezhutu_passive",
    labelEn: "எழுது → எழுதப்பட்டது",
    labelTa: "எழுது → எழுதப்பட்டது",
    request: {
      lemma: "எழுது",
      pos: "verb",
      verb_class: "class3",
      profile: "senthamizh-v1",
      use_lexicon: true,
      features: {
        construction: "auxiliary_chain",
        tense: "past",
        polarity: "affirmative",
        mood: "finite",
        png: "third_sg_neut",
        auxiliaries: ["படு"],
      },
    },
  },
  {
    id: "verb_padi_modal",
    labelEn: "படி → படிக்கலாம்",
    labelTa: "படி → படிக்கலாம்",
    request: {
      lemma: "படி",
      pos: "verb",
      verb_class: "class6",
      profile: "senthamizh-v1",
      use_lexicon: true,
      features: {
        construction: "modal_aaku",
        polarity: "affirmative",
        mood: "modal",
      },
    },
  },
  {
    id: "verb_sey_participial",
    labelEn: "செய் → செய்வது",
    labelTa: "செய் → செய்வது",
    request: {
      lemma: "செய்",
      pos: "verb",
      verb_class: "class1a",
      profile: "senthamizh-v1",
      use_lexicon: true,
      features: {
        construction: "participial_noun",
        number: "singular",
        case: "nominative",
        tense: "future",
        polarity: "affirmative",
        mood: "participial_noun",
        png: "third_sg_neut",
        nominalizer: "அது",
      },
    },
  },
  {
    id: "pronoun_atu_clitics",
    labelEn: "அது → அதுதானே",
    labelTa: "அது → அதுதானே",
    request: {
      lemma: "அது",
      pos: "pronoun",
      profile: "senthamizh-v1",
      use_lexicon: true,
      features: {
        number: "singular",
        case: "nominative",
        clitics: ["தான்", "ஏ"],
      },
    },
  },
];

const CASES = [
  { value: "nominative", en: "Nominative (எழுவாய் - 1)", ta: "எழுவாய் (1)" },
  { value: "accusative", en: "Accusative (ஐ - 2)", ta: "இரண்டாம் வேற்றுமை (ஐ)" },
  { value: "instrumental", en: "Instrumental (ஆல் - 3)", ta: "மூன்றாம் வேற்றுமை (ஆல்)" },
  { value: "sociative", en: "Sociative (உடன் / ஓடு - 3)", ta: "உடனிகழ்ச்சி (உடன் / ஓடு)" },
  { value: "dative", en: "Dative (கு / உக்கு - 4)", ta: "நான்காம் வேற்றுமை (கு)" },
  { value: "ablative", en: "Ablative (இலிருந்து - 5)", ta: "ஐந்தாம் வேற்றுமை (இலிருந்து)" },
  { value: "genitive", en: "Genitive (உடைய / இன் - 6)", ta: "ஆறாம் வேற்றுமை (உடைய / இன்)" },
  { value: "locative", en: "Locative (இல் - 7)", ta: "ஏழாம் வேற்றுமை (இல்)" },
  { value: "vocative", en: "Vocative (ஏ / ஆய் - 8)", ta: "விளி வேற்றுமை (8)" },
] as const;

const POSTPOSITIONS = [
  "இருந்து",
  "நின்று",
  "வரை",
  "பற்றி",
  "போல",
  "உடன்",
  "மூலம்",
  "ஆக",
  "உள்ள",
  "அற்ற",
  "இல்லாத",
  "தோறும்",
  "முன்",
  "பின்",
  "மேல்",
  "கீழ்",
] as const;

const CLITICS = [
  "மட்டும்",
  "கூட",
  "ஆவது",
  "தான்",
  "உம்",
  "ஏ",
  "ஓ",
  "ஆ",
  "ஆம்",
] as const;

const VERB_CLASSES = [
  { value: "class1a", en: "Class 1a (Graul 1 / Madras 1 — செய்)", ta: "வகுப்பு 1a (செய்)" },
  { value: "class1b", en: "Class 1b (Graul 1 / Madras 3 — கொல்)", ta: "வகுப்பு 1b (கொல்)" },
  { value: "class1c", en: "Class 1c (Graul 1 / Madras 2 — ஆள்)", ta: "வகுப்பு 1c (ஆள்)" },
  { value: "class2", en: "Class 2 (Graul 2 / Madras 4 — அறி)", ta: "வகுப்பு 2 (அறி)" },
  { value: "class3", en: "Class 3 (Graul 3 / Madras 5 — ஆக்கு / எழுது)", ta: "வகுப்பு 3 (ஆக்கு / எழுது)" },
  { value: "class4", en: "Class 4 (Graul 4 / Madras 6 — நகு / விடு)", ta: "வகுப்பு 4 (நகு / விடு)" },
  { value: "class5a_nn", en: "Class 5a-ண் (Graul 5 / Madras 7 — உண்)", ta: "வகுப்பு 5a-ண் (உண்)" },
  { value: "class5a_n", en: "Class 5a-ன் (Graul 5 / Madras 8 — தின்)", ta: "வகுப்பு 5a-ன் (தின்)" },
  { value: "class5b", en: "Class 5b (Graul 5 / Madras 10 — கல்)", ta: "வகுப்பு 5b (கல்)" },
  { value: "class5c", en: "Class 5c (Graul 5 / Madras 9 — கேள்)", ta: "வகுப்பு 5c (கேள்)" },
  { value: "class6", en: "Class 6 (Graul 6 / Madras 11 — படி / பார்)", ta: "வகுப்பு 6 (படி / பார்)" },
  { value: "class7", en: "Class 7 (Graul 7 / Madras 12 — நட)", ta: "வகுப்பு 7 (நட)" },
] as const;

const CONSTRUCTIONS = [
  { value: "simple_finite", en: "Simple Finite (வினைமுற்று)", ta: "தனி வினைமுற்று" },
  { value: "periphrastic_negative_villai", en: "Negative -வில்லை", ta: "எதிர்மறை (-வில்லை)" },
  { value: "periphrastic_negative_maattu", en: "Negative -மாட்டு", ta: "எதிர்மறை (-மாட்டு)" },
  { value: "neuter_negative_aatu", en: "Neuter Negative -ஆது", ta: "அஃறிணை எதிர்மறை (-ஆது)" },
  { value: "non_finite", en: "Non-Finite (Infinitive / Participle / Conditional)", ta: "எச்ச வினை (எச்சம் / நிபந்தனை)" },
  { value: "participial_noun", en: "Participial Noun (வினையாலணையும் பெயர்)", ta: "வினையாலணையும் பெயர்" },
  { value: "imperative", en: "Imperative (ஏவல்)", ta: "ஏவல் வினை" },
  { value: "optative", en: "Optative (வியங்கோள்)", ta: "வியங்கோள் வினை" },
  { value: "modal_aaku", en: "Modal (-லாம்)", ta: "வியங்கோள் / அனுமதி (-லாம்)" },
  { value: "auxiliary_chain", en: "Auxiliary Chain (துணைவினை)", ta: "துணைவினைத் தொடர்" },
  { value: "defective", en: "Defective Verb (குறைவினை)", ta: "குறைவினை (உள் / இல் / வேண்டு)" },
] as const;

const NON_FINITE_MOODS = [
  { value: "infinitive", en: "Infinitive (செய்ய / படிக்க)", ta: "செயவென் எச்சம் (Infinitive)" },
  { value: "vinaiyecham", en: "Vinaiyecham (செய்து / படித்து)", ta: "வினையெச்சம்" },
  { value: "peyarecham", en: "Peyarecham (படித்த / படிக்கும்)", ta: "பெயரெச்சம்" },
  { value: "conditional", en: "Conditional (படித்தால்)", ta: "நிபந்தனை எச்சம் (-ஆல்)" },
  { value: "negative_conditional", en: "Negative Conditional (-ஆவிட்டால்)", ta: "எதிர்மறை நிபந்தனை (-ஆவிட்டால்)" },
] as const;

const PNG_OPTIONS = [
  { value: "first_sg", en: "1st Sg (நான் / -ஏன்)", ta: "தன்மை ஒருமை (-ஏன்)" },
  { value: "first_pl", en: "1st Pl (நாம் / -ஓம்)", ta: "தன்மைப் பன்மை (-ஓம்)" },
  { value: "second_sg", en: "2nd Sg (நீ / -ஆய்)", ta: "முன்னிலை ஒருமை (-ஆய்)" },
  { value: "second_pl", en: "2nd Pl (நீங்கள் / -ஈர்கள்)", ta: "முன்னிலைப் பன்மை (-ஈர்கள்)" },
  { value: "third_sg_masc", en: "3rd Sg Masc (அவன் / -ஆன்)", ta: "படர்க்கை ஆண்பால் (-ஆன்)" },
  { value: "third_sg_fem", en: "3rd Sg Fem (அவள் / -ஆள்)", ta: "படர்க்கை பெண்பால் (-ஆள்)" },
  { value: "third_sg_hon", en: "3rd Sg Hon (அவர் / -ஆர்)", ta: "படர்க்கை பலர்பால் மரியாதை (-ஆர்)" },
  { value: "third_sg_neut", en: "3rd Sg Neut (அது / -அது)", ta: "படர்க்கை ஒன்றன்பால் (-அது)" },
  { value: "third_pl_epicene", en: "3rd Pl Epicene (அவர்கள் / -ஆர்கள்)", ta: "படர்க்கை பலர்பால் (-ஆர்கள்)" },
  { value: "third_pl_neut", en: "3rd Pl Neut (அவை / -அன)", ta: "படர்க்கை பலவின்பால் (-அன)" },
] as const;

const AUXILIARIES = [
  { value: "படு", en: "படு (passive)", ta: "படு (செயப்பாட்டு)" },
  { value: "விடு", en: "விடு (completive)", ta: "விடு (முழுமை)" },
  { value: "இரு", en: "இரு (perfective)", ta: "இரு (நிலை)" },
  { value: "கொள்", en: "கொள் (reflexive/cont.)", ta: "கொள் (தற்கிழமை)" },
  { value: "வை", en: "வை (causative)", ta: "வை (பிறவினை)" },
  { value: "வா", en: "வா (progressive)", ta: "வா (தொடர்ச்சி)" },
  { value: "பார்", en: "பார் (attemptive)", ta: "பார் (முயற்சி)" },
  { value: "கொடு", en: "கொடு (benefactive)", ta: "கொடு (பயன்)" },
  { value: "போ", en: "போ (inchoative)", ta: "போ (முடிவு)" },
  { value: "ஆகு", en: "ஆகு (inchoative)", ta: "ஆகு (மாற்றம்)" },
] as const;

const NOMINALIZERS = [
  { value: "அவன்", png: "third_sg_masc", number: "singular" },
  { value: "அவள்", png: "third_sg_fem", number: "singular" },
  { value: "அவர்", png: "third_sg_hon", number: "singular" },
  { value: "அவர்கள்", png: "third_pl_epicene", number: "plural" },
  { value: "அது", png: "third_sg_neut", number: "singular" },
  { value: "அவை", png: "third_pl_neut", number: "plural" },
] as const;

const SLOT_LABELS: Record<string, { en: string; ta: string; style: string }> = {
  pakuti: {
    en: "Root (pakuti)",
    ta: "பகுதி",
    style: "bg-[var(--color-semman-light)] text-[var(--color-semman)] border-[var(--color-semman)]/30",
  },
  vikaram: {
    en: "Stem change (vikāram)",
    ta: "விகாரம்",
    style: "bg-amber-500/15 text-amber-800 dark:text-amber-300 border-amber-500/35",
  },
  oblique: {
    en: "Oblique stem",
    ta: "சாரியை/வேற்றுமை அடி",
    style: "bg-amber-500/15 text-amber-800 dark:text-amber-300 border-amber-500/35",
  },
  plural: {
    en: "Plural",
    ta: "பன்மை விகுதி",
    style: "bg-sky-500/15 text-sky-800 dark:text-sky-300 border-sky-500/35",
  },
  chariyai: {
    en: "Cāriyai",
    ta: "சாரியை",
    style: "bg-purple-500/15 text-purple-800 dark:text-purple-300 border-purple-500/35",
  },
  sandhi: {
    en: "Sandhi",
    ta: "சந்தி",
    style: "bg-indigo-500/15 text-indigo-800 dark:text-indigo-300 border-indigo-500/35",
  },
  idainilai: {
    en: "Tense (idainilai)",
    ta: "இடைநிலை",
    style: "bg-emerald-500/15 text-emerald-800 dark:text-emerald-300 border-emerald-500/35",
  },
  auxiliary: {
    en: "Auxiliary",
    ta: "துணைவினை",
    style: "bg-teal-500/15 text-teal-800 dark:text-teal-300 border-teal-500/35",
  },
  nominalizer: {
    en: "Nominalizer",
    ta: "பெயராக்கி",
    style: "bg-cyan-500/15 text-cyan-800 dark:text-cyan-300 border-cyan-500/35",
  },
  vikuti: {
    en: "Ending (vikuti)",
    ta: "விகுதி",
    style: "bg-blue-500/15 text-blue-800 dark:text-blue-300 border-blue-500/35",
  },
  case: {
    en: "Case",
    ta: "வேற்றுமை உருபு",
    style: "bg-sky-500/15 text-sky-800 dark:text-sky-300 border-sky-500/35",
  },
  postposition: {
    en: "Postposition",
    ta: "சொல்லுருபு",
    style: "bg-orange-500/15 text-orange-800 dark:text-orange-300 border-orange-500/35",
  },
  clitic: {
    en: "Clitic",
    ta: "இடைச்சொல்",
    style: "bg-rose-500/15 text-rose-800 dark:text-rose-300 border-rose-500/35",
  },
};

export interface GenerateFormState {
  lemma: string;
  pos: "noun" | "verb" | "pronoun";
  verbClass: string;
  number: string;
  caseTag: string;
  postposition: string;
  construction: string;
  mood: string;
  tense: string;
  polarity: string;
  png: string;
  auxiliaries: string[];
  nominalizer: string;
  clitics: string[];
  useLexicon: boolean;
}

export function buildGenerateRequest(form: GenerateFormState): tt.MorphGenerateRequest {
  const features: tt.MorphFeatures = {};

  if (form.pos === "noun" || form.pos === "pronoun") {
    if (form.number) features.number = form.number;
    if (form.caseTag) features.case = form.caseTag;
    if (form.postposition) features.postpositions = [form.postposition];
    if (form.clitics.length > 0) features.clitics = [...form.clitics];
    return {
      lemma: form.lemma,
      pos: form.pos,
      profile: "senthamizh-v1",
      use_lexicon: form.useLexicon,
      features,
    };
  }

  // Verb request
  features.construction = form.construction;
  if (form.mood) features.mood = form.mood;
  if (form.polarity) features.polarity = form.polarity;

  if (form.construction === "simple_finite") {
    if (form.tense) features.tense = form.tense;
    if (form.png) features.png = form.png;
  } else if (form.construction === "periphrastic_negative_maattu") {
    if (form.png) features.png = form.png;
  } else if (form.construction === "neuter_negative_aatu") {
    features.png = "third_sg_neut";
  } else if (form.construction === "non_finite") {
    if (
      form.mood === "peyarecham" ||
      form.mood === "vinaiyecham" ||
      form.mood === "conditional"
    ) {
      if (form.polarity !== "negative" && form.tense) {
        features.tense = form.tense;
      }
    }
  } else if (form.construction === "participial_noun") {
    if (form.polarity !== "negative" && form.tense) {
      features.tense = form.tense;
    }
    if (form.nominalizer) features.nominalizer = form.nominalizer;
    if (form.png) features.png = form.png;
    if (form.number) features.number = form.number;
    if (form.caseTag) features.case = form.caseTag;
    if (form.postposition) features.postpositions = [form.postposition];
  } else if (form.construction === "imperative") {
    features.png = form.png === "second_pl" ? "second_pl" : "second_sg";
  } else if (form.construction === "auxiliary_chain") {
    if (form.tense) features.tense = form.tense;
    if (form.png) features.png = form.png;
    if (form.auxiliaries.length > 0) features.auxiliaries = [...form.auxiliaries];
  } else if (form.construction === "defective") {
    if (form.tense) features.tense = form.tense;
    if (form.png) features.png = form.png;
  }

  if (form.clitics.length > 0) {
    features.clitics = [...form.clitics];
  }

  return {
    lemma: form.lemma,
    pos: "verb",
    ...(form.verbClass ? { verb_class: form.verbClass } : {}),
    profile: "senthamizh-v1",
    use_lexicon: form.useLexicon,
    features,
  };
}

function formStateFromRequest(req: tt.MorphGenerateRequest): GenerateFormState {
  const f = req.features ?? {};
  const pos = req.pos === "verb" || req.pos === "pronoun" ? req.pos : "noun";
  return {
    lemma: req.lemma,
    pos,
    verbClass: req.verb_class ?? f.verb_class?.sub_class ?? "",
    number: f.number ?? (pos === "verb" ? "singular" : "singular"),
    caseTag: f.case ?? "",
    postposition: f.postpositions?.[0] ?? "",
    construction: f.construction ?? "simple_finite",
    mood: f.mood ?? (pos === "verb" ? "finite" : ""),
    tense: f.tense ?? "past",
    polarity: f.polarity ?? "affirmative",
    png: f.png ?? "third_pl_epicene",
    auxiliaries: f.auxiliaries ? [...f.auxiliaries] : ["படு"],
    nominalizer: f.nominalizer ?? "அது",
    clitics: f.clitics ? [...f.clitics] : [],
    useLexicon: req.use_lexicon ?? true,
  };
}

function formatFeaturesEntries(
  features: tt.MorphFeatures,
  isTa: boolean
): Array<{ label: string; value: string }> {
  const items: Array<{ label: string; value: string }> = [];
  if (features.construction) {
    items.push({ label: isTa ? "அமைப்பு" : "Construction", value: features.construction });
  }
  if (features.verb_class) {
    const vc = features.verb_class;
    const parts = [`Graul ${vc.graul_class}`];
    if (vc.sub_class) parts.push(vc.sub_class);
    if (vc.madras_class !== undefined) parts.push(`Madras ${vc.madras_class}`);
    if (vc.irregular) parts.push(isTa ? "முறைதவறிய" : "irregular");
    items.push({ label: isTa ? "வினை வகுப்பு" : "Verb class", value: parts.join(" · ") });
  }
  if (features.tense) items.push({ label: isTa ? "காலம்" : "Tense", value: features.tense });
  if (features.polarity) items.push({ label: isTa ? "நிலை" : "Polarity", value: features.polarity });
  if (features.mood) items.push({ label: isTa ? "வகை" : "Mood", value: features.mood });
  if (features.png) items.push({ label: "PNG", value: features.png });
  if (features.number) items.push({ label: isTa ? "எண்" : "Number", value: features.number });
  if (features.case) {
    const caseStr = features.case_number
      ? `${features.case} (#${features.case_number})`
      : features.case;
    items.push({ label: isTa ? "வேற்றுமை" : "Case", value: caseStr });
  }
  if (features.nominalizer) {
    items.push({ label: isTa ? "பெயராக்கி" : "Nominalizer", value: features.nominalizer });
  }
  if (features.auxiliaries && features.auxiliaries.length > 0) {
    items.push({
      label: isTa ? "துணைவினை" : "Auxiliaries",
      value: features.auxiliaries.join(" + "),
    });
  }
  if (features.postpositions && features.postpositions.length > 0) {
    items.push({
      label: isTa ? "சொல்லுருபு" : "Postpositions",
      value: features.postpositions.join(" + "),
    });
  }
  if (features.clitics && features.clitics.length > 0) {
    items.push({
      label: isTa ? "இடைச்சொல்" : "Clitics",
      value: features.clitics.join(" + "),
    });
  }
  return items;
}

type MorphTab = "analyze" | "stem" | "compound" | "generate";

export interface MorphologyToolProps {
  engineReady?: boolean;
}

export function MorphologyTool({ engineReady }: MorphologyToolProps) {
  const { language, t } = useLanguage();
  const ready = engineReady ?? isEngineReady();
  const isTa = language === "ta";
  const copy = t.tools.morphology;

  const [activeTab, setActiveTab] = useState<MorphTab>("analyze");
  const [useLexicon, setUseLexicon] = useState<boolean>(true);

  // --- Analyze state ---
  const [analyzeWord, setAnalyzeWord] = useState<string>(MORPH_ANALYZE_EXAMPLES[0].word);
  const [maxAnalyses, setMaxAnalyses] = useState<number>(8);

  // --- Stem state ---
  const [stemWord, setStemWord] = useState<string>(MORPH_STEM_EXAMPLES[0].word);

  // --- Compound split state ---
  const [compoundWord, setCompoundWord] = useState<string>(MORPH_COMPOUND_EXAMPLES[0].word);
  const [maxDepth, setMaxDepth] = useState<number>(3);
  const [maxSplits, setMaxSplits] = useState<number>(8);
  const [poeticCompound, setPoeticCompound] = useState<boolean>(false);

  // --- Generate state ---
  const [genForm, setGenForm] = useState<GenerateFormState>(() =>
    formStateFromRequest(MORPH_GENERATE_PRESETS[0].request)
  );
  const [showAdvancedJson, setShowAdvancedJson] = useState<boolean>(false);
  const [useCustomJson, setUseCustomJson] = useState<boolean>(false);
  const [customJsonText, setCustomJsonText] = useState<string>(() =>
    JSON.stringify(MORPH_GENERATE_PRESETS[0].request, null, 2)
  );
  const [appliedCustomRequest, setAppliedCustomRequest] =
    useState<tt.MorphGenerateRequest | null>(null);
  const [customJsonParseError, setCustomJsonParseError] = useState<string | null>(null);

  // ---------------------------------------------------------------------------
  // Live WASM Evaluation
  // ---------------------------------------------------------------------------

  const analyzeEval = useMemo(() => {
    if (!ready) {
      return { result: null as tt.MorphAnalyzeResult | null, error: null as string | null };
    }
    try {
      const result = morphAnalyze(analyzeWord, {
        profile: "senthamizh-v1",
        max_analyses: maxAnalyses,
        use_lexicon: useLexicon,
      });
      return { result, error: null };
    } catch (err) {
      return { result: null, error: err instanceof Error ? err.message : String(err) };
    }
  }, [ready, analyzeWord, maxAnalyses, useLexicon]);

  const stemEval = useMemo(() => {
    if (!ready) {
      return { result: null as tt.MorphStemResult | null, error: null as string | null };
    }
    try {
      const result = morphStem(stemWord, {
        profile: "senthamizh-v1",
        use_lexicon: useLexicon,
      });
      return { result, error: null };
    } catch (err) {
      return { result: null, error: err instanceof Error ? err.message : String(err) };
    }
  }, [ready, stemWord, useLexicon]);

  const compoundEval = useMemo(() => {
    if (!ready) {
      return { result: null as tt.MorphSplitCompoundResult | null, error: null as string | null };
    }
    try {
      const result = morphSplitCompound(compoundWord, {
        profile: "senthamizh-v1",
        max_depth: maxDepth,
        max_splits: maxSplits,
        poetic: poeticCompound,
        use_lexicon: useLexicon,
      });
      return { result, error: null };
    } catch (err) {
      return { result: null, error: err instanceof Error ? err.message : String(err) };
    }
  }, [ready, compoundWord, maxDepth, maxSplits, poeticCompound, useLexicon]);

  const activeGenerateRequest = useMemo<tt.MorphGenerateRequest>(() => {
    if (useCustomJson && appliedCustomRequest) {
      return appliedCustomRequest;
    }
    return buildGenerateRequest({ ...genForm, useLexicon });
  }, [useCustomJson, appliedCustomRequest, genForm, useLexicon]);

  const generateEval = useMemo(() => {
    if (!ready) {
      return { result: null as tt.MorphGenerateResult | null, error: null as string | null };
    }
    try {
      const result = morphGenerate(activeGenerateRequest);
      return { result, error: null };
    } catch (err) {
      return { result: null, error: err instanceof Error ? err.message : String(err) };
    }
  }, [ready, activeGenerateRequest]);

  // ---------------------------------------------------------------------------
  // Handlers
  // ---------------------------------------------------------------------------

  const updateForm = useCallback((patch: Partial<GenerateFormState>) => {
    setGenForm((prev) => {
      const next = { ...prev, ...patch };
      setUseCustomJson(false);
      setCustomJsonParseError(null);
      setCustomJsonText(JSON.stringify(buildGenerateRequest(next), null, 2));
      return next;
    });
  }, []);

  const handleConstructionChange = (nextConstruction: string) => {
    const patch: Partial<GenerateFormState> = { construction: nextConstruction };
    if (nextConstruction === "simple_finite") {
      patch.mood = "finite";
      patch.polarity = "affirmative";
      if (!genForm.tense) patch.tense = "past";
      if (!genForm.png) patch.png = "third_pl_epicene";
    } else if (nextConstruction === "periphrastic_negative_villai") {
      patch.mood = "finite";
      patch.polarity = "negative";
    } else if (nextConstruction === "periphrastic_negative_maattu") {
      patch.mood = "finite";
      patch.polarity = "negative";
      if (!genForm.png) patch.png = "first_sg";
    } else if (nextConstruction === "neuter_negative_aatu") {
      patch.mood = "finite";
      patch.polarity = "negative";
      patch.png = "third_sg_neut";
    } else if (nextConstruction === "non_finite") {
      patch.mood = "infinitive";
      patch.polarity = "affirmative";
    } else if (nextConstruction === "participial_noun") {
      patch.mood = "participial_noun";
      patch.polarity = "affirmative";
      if (!genForm.tense) patch.tense = "future";
      const nom = NOMINALIZERS.find((n) => n.value === genForm.nominalizer) ?? NOMINALIZERS[4];
      patch.nominalizer = nom.value;
      patch.png = nom.png;
      patch.number = nom.number;
      if (!genForm.caseTag) patch.caseTag = "nominative";
    } else if (nextConstruction === "imperative") {
      patch.mood = "imperative";
      patch.polarity = "affirmative";
      patch.png = genForm.png === "second_pl" ? "second_pl" : "second_sg";
    } else if (nextConstruction === "optative") {
      patch.mood = "optative";
      patch.polarity = "affirmative";
    } else if (nextConstruction === "modal_aaku") {
      patch.mood = "modal";
      patch.polarity = "affirmative";
    } else if (nextConstruction === "auxiliary_chain") {
      patch.mood = "finite";
      patch.polarity = "affirmative";
      if (!genForm.tense) patch.tense = "past";
      if (!genForm.png) patch.png = "third_sg_neut";
      if (genForm.auxiliaries.length === 0) patch.auxiliaries = ["படு"];
    } else if (nextConstruction === "defective") {
      patch.mood = "modal";
      patch.polarity = "affirmative";
    }
    updateForm(patch);
  };

  const handleNonFiniteMoodChange = (nextMood: string) => {
    const patch: Partial<GenerateFormState> = { mood: nextMood };
    if (nextMood === "negative_conditional") {
      patch.polarity = "negative";
    } else if (nextMood === "infinitive") {
      patch.polarity = "affirmative";
    } else {
      if (genForm.polarity === "negative" && nextMood !== "peyarecham" && nextMood !== "vinaiyecham") {
        patch.polarity = "affirmative";
      }
      if (!genForm.tense) patch.tense = "past";
    }
    updateForm(patch);
  };

  const toggleClitic = (clitic: string) => {
    const exists = genForm.clitics.includes(clitic);
    if (exists) {
      updateForm({ clitics: genForm.clitics.filter((c) => c !== clitic) });
    } else if (genForm.clitics.length < 3) {
      updateForm({ clitics: [...genForm.clitics, clitic] });
    }
  };

  const toggleAuxiliary = (aux: string) => {
    const exists = genForm.auxiliaries.includes(aux);
    if (exists) {
      if (genForm.auxiliaries.length > 1) {
        updateForm({ auxiliaries: genForm.auxiliaries.filter((a) => a !== aux) });
      }
    } else if (genForm.auxiliaries.length < 2) {
      updateForm({ auxiliaries: [...genForm.auxiliaries, aux] });
    }
  };

  const handleLoadGeneratePreset = (preset: MorphGeneratePreset) => {
    const nextForm = formStateFromRequest({
      ...preset.request,
      use_lexicon: useLexicon,
    });
    setGenForm(nextForm);
    setUseCustomJson(false);
    setAppliedCustomRequest(null);
    setCustomJsonParseError(null);
    setCustomJsonText(JSON.stringify(buildGenerateRequest(nextForm), null, 2));
  };

  const handleApplyCustomJson = () => {
    try {
      const parsed = JSON.parse(customJsonText) as tt.MorphGenerateRequest;
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        throw new Error(isTa ? "செல்லுபடியாகும் JSON பொருள் தேவை." : "Expected a JSON object.");
      }
      setAppliedCustomRequest(parsed);
      setUseCustomJson(true);
      setCustomJsonParseError(null);
    } catch (err) {
      setCustomJsonParseError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleResetCustomJson = () => {
    setUseCustomJson(false);
    setAppliedCustomRequest(null);
    setCustomJsonParseError(null);
    setCustomJsonText(JSON.stringify(buildGenerateRequest({ ...genForm, useLexicon }), null, 2));
  };

  const sendAnalysisToGenerate = (analysis: tt.MorphAnalysis) => {
    if (analysis.pos !== "noun" && analysis.pos !== "verb" && analysis.pos !== "pronoun") {
      return;
    }
    const nextForm = formStateFromRequest({
      lemma: analysis.lemma,
      pos: analysis.pos,
      verb_class: analysis.features.verb_class?.sub_class,
      use_lexicon: useLexicon,
      features: analysis.features,
    });
    setGenForm(nextForm);
    setUseCustomJson(false);
    setCustomJsonParseError(null);
    setCustomJsonText(JSON.stringify(buildGenerateRequest(nextForm), null, 2));
    setActiveTab("generate");
  };

  const sendWordToAnalyze = (word: string) => {
    setAnalyzeWord(word);
    setActiveTab("analyze");
  };

  // ---------------------------------------------------------------------------
  // Shared Sub-Renderers
  // ---------------------------------------------------------------------------

  const renderSegments = (segments: tt.MorphSegment[]) => (
    <div className="space-y-2.5">
      <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
        {copy.segmentsHeading}
      </div>
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2.5">
        {segments.map((seg, idx) => {
          const slotMeta = SLOT_LABELS[seg.slot];
          return (
            <div
              key={`${seg.slot}-${seg.start_unit}-${idx}`}
              className="rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] p-3 space-y-2 min-w-0"
            >
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <span
                  className={`inline-flex items-center px-2 py-0.5 rounded-full text-[11px] font-semibold border ${
                    slotMeta?.style ??
                    "bg-[var(--bg-raised)] text-[var(--color-mai)] border-[var(--border-line)]"
                  }`}
                >
                  {slotMeta ? (isTa ? slotMeta.ta : slotMeta.en) : seg.slot}
                </span>
                <span className="text-[11px] font-mono-tamil text-[var(--color-muted)]">
                  u{seg.start_unit}..{seg.end_unit} · b{seg.start_byte}..{seg.end_byte}
                </span>
              </div>

              <div className="flex items-baseline justify-between gap-2">
                <div className="min-w-0">
                  <div className="text-[10px] uppercase tracking-wider text-[var(--color-muted)]">
                    {copy.surfaceLabel}
                  </div>
                  <div className="text-lg font-tamil font-bold text-[var(--color-mai)] break-words">
                    {seg.surface}
                  </div>
                </div>
                <div className="text-right min-w-0">
                  <div className="text-[10px] uppercase tracking-wider text-[var(--color-muted)]">
                    {copy.underlyingLabel}
                  </div>
                  <div className="text-sm font-tamil font-medium text-[var(--color-semman)] break-words">
                    {seg.underlying}
                  </div>
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-1.5 pt-1 border-t border-[var(--border-line)]/70 text-[11px] text-[var(--color-muted)]">
                <span className="font-mono-tamil truncate" title={seg.gloss}>
                  {seg.gloss}
                </span>
                {(seg.fused_left || seg.fused_right) && (
                  <span className="inline-flex items-center gap-1 text-[10px] text-[var(--color-sandhanam)] font-medium">
                    {seg.fused_left && <span>◀ {copy.fusedLeft}</span>}
                    {seg.fused_right && <span>{copy.fusedRight} ▶</span>}
                  </span>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );

  const renderErrorBanner = (message: string) => (
    <div
      role="alert"
      className="p-3.5 rounded-xl border border-red-300 dark:border-red-800/70 bg-red-50/80 dark:bg-red-950/30 text-xs sm:text-sm text-red-700 dark:text-red-300 flex items-start gap-2.5"
    >
      <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
      <span className="break-words">{message}</span>
    </div>
  );

  const renderLoadingCard = () => (
    <Card className="p-6">
      <div
        role="status"
        aria-live="polite"
        className="flex items-center justify-center gap-2.5 text-sm text-[var(--color-muted)]"
      >
        <Loader2 className="w-4 h-4 animate-spin text-[var(--color-semman)]" />
        <span>{t.shell.engineLoading}</span>
      </div>
    </Card>
  );

  const renderLexiconToggle = (id: string) => (
    <label
      htmlFor={id}
      className="inline-flex items-center gap-2 text-xs text-[var(--color-mai)] cursor-pointer select-none min-h-[36px]"
    >
      <input
        id={id}
        type="checkbox"
        checked={useLexicon}
        onChange={(e) => setUseLexicon(e.target.checked)}
        className="h-4 w-4 rounded border-[var(--border-line)] accent-[var(--color-semman)] cursor-pointer"
      />
      <span>{copy.useLexiconLabel}</span>
    </label>
  );

  return (
    <div className="space-y-6">
      <ToolHeader
        title={copy.title}
        description={copy.desc}
        meta={<Badge variant="mono">senthamizh-v1</Badge>}
      />

      <Tabs
        value={activeTab}
        onValueChange={(val) => setActiveTab(val as MorphTab)}
        className="w-full"
      >
        <TabsList aria-label={copy.title} className="w-full sm:w-auto">
          <TabsTrigger value="analyze" className="gap-1.5">
            <Layers className="w-3.5 h-3.5 shrink-0" />
            <span>{copy.tabAnalyze}</span>
          </TabsTrigger>
          <TabsTrigger value="stem" className="gap-1.5">
            <Sprout className="w-3.5 h-3.5 shrink-0" />
            <span>{copy.tabStem}</span>
          </TabsTrigger>
          <TabsTrigger value="compound" className="gap-1.5">
            <Scissors className="w-3.5 h-3.5 shrink-0" />
            <span>{copy.tabCompound}</span>
          </TabsTrigger>
          <TabsTrigger value="generate" className="gap-1.5">
            <Sparkles className="w-3.5 h-3.5 shrink-0" />
            <span>{copy.tabGenerate}</span>
          </TabsTrigger>
        </TabsList>

        {/* =============================================================== */}
        {/* TAB 1: ANALYZE                                                  */}
        {/* =============================================================== */}
        <TabsContent value="analyze" className="space-y-5">
          <Card className="p-4 sm:p-5 space-y-4">
            <div className="space-y-1.5">
              <div className="flex items-center justify-between gap-2">
                <label
                  htmlFor="morph-analyze-word"
                  className="text-xs font-semibold text-[var(--color-mai)]"
                >
                  {copy.wordInputLabel}
                </label>
                {analyzeWord && (
                  <button
                    type="button"
                    onClick={() => setAnalyzeWord("")}
                    aria-label={t.actions.clear}
                    className="inline-flex items-center gap-1 text-xs text-[var(--color-muted)] hover:text-[var(--color-semman)] cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                    <span>{t.actions.clear}</span>
                  </button>
                )}
              </div>
              <input
                id="morph-analyze-word"
                type="text"
                value={analyzeWord}
                onChange={(e) => setAnalyzeWord(e.target.value)}
                placeholder={copy.wordPlaceholder}
                className="w-full min-h-[46px] px-4 py-2.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-line)] font-tamil text-lg sm:text-xl text-[var(--color-mai)] placeholder:text-[var(--color-muted)]/60 focus:outline-none focus:border-[var(--color-semman)]"
              />
            </div>

            <div className="space-y-2">
              <div className="text-xs font-medium text-[var(--color-muted)]">
                {copy.examplesLabel}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {MORPH_ANALYZE_EXAMPLES.map((ex) => {
                  const active = analyzeWord === ex.word;
                  return (
                    <Button
                      aria-pressed={active}
                      key={ex.id}
                      type="button"
                      variant="chip"
                      size="sm"
                      data-active={active}
                      onClick={() => setAnalyzeWord(ex.word)}
                      className="font-tamil"
                    >
                      {isTa ? ex.labelTa : ex.labelEn}
                    </Button>
                  );
                })}
              </div>
            </div>

            <div className="pt-2 border-t border-[var(--border-line)]/70 flex flex-wrap items-center justify-between gap-3">
              <div className="flex flex-wrap items-center gap-4">
                <div className="flex items-center gap-2">
                  <label
                    htmlFor="morph-analyze-max"
                    className="text-xs font-medium text-[var(--color-muted)]"
                  >
                    {copy.maxAnalysesLabel}
                  </label>
                  <select
                    id="morph-analyze-max"
                    value={maxAnalyses}
                    onChange={(e) => setMaxAnalyses(Number(e.target.value))}
                    className="h-9 px-2.5 rounded-lg border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                  >
                    {[4, 8, 16, 32].map((n) => (
                      <option key={n} value={n}>
                        {n}
                      </option>
                    ))}
                  </select>
                </div>
                {renderLexiconToggle("morph-analyze-lexicon")}
              </div>

              {analyzeEval.result && (
                <CopyButton
                  text={JSON.stringify(analyzeEval.result, null, 2)}
                  label={copy.copyJson}
                  copiedLabel={t.actions.copied}
                  size="sm"
                />
              )}
            </div>
          </Card>

          {!ready && renderLoadingCard()}
          {ready && analyzeEval.error && renderErrorBanner(analyzeEval.error)}

          {ready && analyzeEval.result && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <h2 className="text-sm font-semibold text-[var(--color-mai)]">
                    {copy.analysesHeading}
                  </h2>
                  <Badge variant="terracotta">
                    {analyzeEval.result.analyses.length}
                  </Badge>
                  {analyzeEval.result.truncated && (
                    <Badge variant="sandhanam">{copy.truncatedNotice}</Badge>
                  )}
                </div>
                {analyzeEval.result.surface && (
                  <span className="text-xs font-tamil text-[var(--color-muted)]">
                    {copy.surfaceLabel}:{" "}
                    <strong className="text-[var(--color-mai)]">
                      {analyzeEval.result.surface}
                    </strong>
                  </span>
                )}
              </div>

              {analyzeEval.result.analyses.length === 0 ? (
                <Card className="p-5 text-sm text-[var(--color-muted)]">
                  {copy.noAnalyses}
                </Card>
              ) : (
                analyzeEval.result.analyses.map((analysis, index) => {
                  const featureEntries = formatFeaturesEntries(analysis.features, isTa);
                  const canGenerate =
                    analysis.pos === "noun" ||
                    analysis.pos === "verb" ||
                    analysis.pos === "pronoun";
                  return (
                    <Card key={`${analysis.lemma}-${analysis.pos}-${index}`} className="p-4 sm:p-5 space-y-4">
                      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 pb-3 border-b border-[var(--border-line)]">
                        <div className="flex flex-wrap items-center gap-2.5 min-w-0">
                          <span className="w-6 h-6 rounded-full bg-[var(--bg-raised)] border border-[var(--border-line)] text-xs font-semibold text-[var(--color-muted)] inline-flex items-center justify-center shrink-0">
                            {index + 1}
                          </span>
                          <div>
                            <div className="text-[11px] text-[var(--color-muted)]">
                              {copy.lemmaLabel}
                            </div>
                            <div className="text-xl sm:text-2xl font-tamil font-bold text-[var(--color-mai)] break-words">
                              {analysis.lemma}
                            </div>
                          </div>
                          <Badge variant="terracotta">{analysis.pos}</Badge>
                          <Badge variant="outline">{analysis.stem_source}</Badge>
                        </div>

                        <div className="flex flex-wrap items-center gap-2 shrink-0">
                          <CopyButton
                            text={analysis.lemma}
                            label={t.actions.copy}
                            copiedLabel={t.actions.copied}
                            size="sm"
                          />
                          {canGenerate && (
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              onClick={() => sendAnalysisToGenerate(analysis)}
                            >
                              <span>{copy.sendToGenerate}</span>
                              <ArrowRight className="w-3.5 h-3.5 ml-1" />
                            </Button>
                          )}
                        </div>
                      </div>

                      {featureEntries.length > 0 && (
                        <div className="space-y-2">
                          <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
                            {copy.featuresHeading}
                          </div>
                          <div className="flex flex-wrap gap-2">
                            {featureEntries.map((item) => (
                              <div
                                key={`${item.label}-${item.value}`}
                                className="px-2.5 py-1 rounded-lg border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs flex items-center gap-1.5"
                              >
                                <span className="text-[var(--color-muted)]">{item.label}:</span>
                                <span className="font-medium font-tamil text-[var(--color-mai)]">
                                  {item.value}
                                </span>
                              </div>
                            ))}
                          </div>
                        </div>
                      )}

                      {analysis.segments.length > 0 && renderSegments(analysis.segments)}

                      {analysis.punarchi_rules && analysis.punarchi_rules.length > 0 && (
                        <div className="space-y-1.5 pt-1">
                          <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
                            {copy.punarchiRulesHeading}
                          </div>
                          <div className="flex flex-wrap gap-1.5">
                            {analysis.punarchi_rules.map((rule) => (
                              <Badge key={rule} variant="mono">
                                {rule}
                              </Badge>
                            ))}
                          </div>
                        </div>
                      )}
                    </Card>
                  );
                })
              )}
            </div>
          )}
        </TabsContent>

        {/* =============================================================== */}
        {/* TAB 2: STEM                                                     */}
        {/* =============================================================== */}
        <TabsContent value="stem" className="space-y-5">
          <Card className="p-4 sm:p-5 space-y-4">
            <div className="space-y-1.5">
              <div className="flex items-center justify-between gap-2">
                <label
                  htmlFor="morph-stem-word"
                  className="text-xs font-semibold text-[var(--color-mai)]"
                >
                  {copy.wordInputLabel}
                </label>
                {stemWord && (
                  <button
                    type="button"
                    onClick={() => setStemWord("")}
                    aria-label={t.actions.clear}
                    className="inline-flex items-center gap-1 text-xs text-[var(--color-muted)] hover:text-[var(--color-semman)] cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                    <span>{t.actions.clear}</span>
                  </button>
                )}
              </div>
              <input
                id="morph-stem-word"
                type="text"
                value={stemWord}
                onChange={(e) => setStemWord(e.target.value)}
                placeholder={copy.wordPlaceholder}
                className="w-full min-h-[46px] px-4 py-2.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-line)] font-tamil text-lg sm:text-xl text-[var(--color-mai)] placeholder:text-[var(--color-muted)]/60 focus:outline-none focus:border-[var(--color-semman)]"
              />
            </div>

            <div className="space-y-2">
              <div className="text-xs font-medium text-[var(--color-muted)]">
                {copy.examplesLabel}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {MORPH_STEM_EXAMPLES.map((ex) => {
                  const active = stemWord === ex.word;
                  return (
                    <Button
                      aria-pressed={active}
                      key={ex.id}
                      type="button"
                      variant="chip"
                      size="sm"
                      data-active={active}
                      onClick={() => setStemWord(ex.word)}
                      className="font-tamil"
                    >
                      {isTa ? ex.labelTa : ex.labelEn}
                    </Button>
                  );
                })}
              </div>
            </div>

            <div className="pt-2 border-t border-[var(--border-line)]/70 flex flex-wrap items-center justify-between gap-3">
              {renderLexiconToggle("morph-stem-lexicon")}
              {stemEval.result && (
                <CopyButton
                  text={JSON.stringify(stemEval.result, null, 2)}
                  label={copy.copyJson}
                  copiedLabel={t.actions.copied}
                  size="sm"
                />
              )}
            </div>
          </Card>

          {!ready && renderLoadingCard()}
          {ready && stemEval.error && renderErrorBanner(stemEval.error)}

          {ready && stemEval.result && (
            <Card className="p-5 sm:p-6 space-y-5">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 border-b border-[var(--border-line)]">
                <div className="space-y-1 min-w-0">
                  <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
                    {copy.lemmaLabel}
                  </div>
                  <div className="flex flex-wrap items-baseline gap-2.5">
                    <span className="text-2xl sm:text-3xl font-tamil font-bold text-[var(--color-mai)] break-words">
                      {stemEval.result.lemma || "—"}
                    </span>
                    <Badge variant="terracotta">{stemEval.result.pos}</Badge>
                    <Badge variant="outline">{stemEval.result.stem_source}</Badge>
                    <Badge variant={stemEval.result.changed ? "sandhanam" : "default"}>
                      {stemEval.result.changed ? copy.changedLabel : copy.unchangedLabel}
                    </Badge>
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-2 shrink-0">
                  {stemEval.result.lemma && (
                    <CopyButton
                      text={stemEval.result.lemma}
                      label={t.actions.copy}
                      copiedLabel={t.actions.copied}
                      size="sm"
                    />
                  )}
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => sendWordToAnalyze(stemWord)}
                  >
                    <span>{copy.sendToAnalyze}</span>
                    <ArrowRight className="w-3.5 h-3.5 ml-1" />
                  </Button>
                </div>
              </div>

              <div className="space-y-2">
                <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
                  {copy.strippedAffixesLabel}
                </div>
                {stemEval.result.stripped_suffixes.length > 0 ? (
                  <div className="flex flex-wrap items-center gap-2">
                    {stemEval.result.stripped_suffixes.map((suffix, idx) => (
                      <Badge key={`${suffix}-${idx}`} variant="default" className="font-tamil text-sm px-3 py-1">
                        -{suffix}
                      </Badge>
                    ))}
                  </div>
                ) : (
                  <p className="text-xs sm:text-sm text-[var(--color-muted)]">
                    {copy.noAffixesStripped}
                  </p>
                )}
              </div>
            </Card>
          )}
        </TabsContent>

        {/* =============================================================== */}
        {/* TAB 3: COMPOUND SPLIT                                           */}
        {/* =============================================================== */}
        <TabsContent value="compound" className="space-y-5">
          <Card className="p-4 sm:p-5 space-y-4">
            <div className="space-y-1.5">
              <div className="flex items-center justify-between gap-2">
                <label
                  htmlFor="morph-compound-word"
                  className="text-xs font-semibold text-[var(--color-mai)]"
                >
                  {copy.wordInputLabel}
                </label>
                {compoundWord && (
                  <button
                    type="button"
                    onClick={() => setCompoundWord("")}
                    aria-label={t.actions.clear}
                    className="inline-flex items-center gap-1 text-xs text-[var(--color-muted)] hover:text-[var(--color-semman)] cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                    <span>{t.actions.clear}</span>
                  </button>
                )}
              </div>
              <input
                id="morph-compound-word"
                type="text"
                value={compoundWord}
                onChange={(e) => setCompoundWord(e.target.value)}
                placeholder={copy.wordPlaceholder}
                className="w-full min-h-[46px] px-4 py-2.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-line)] font-tamil text-lg sm:text-xl text-[var(--color-mai)] placeholder:text-[var(--color-muted)]/60 focus:outline-none focus:border-[var(--color-semman)]"
              />
            </div>

            <div className="space-y-2">
              <div className="text-xs font-medium text-[var(--color-muted)]">
                {copy.examplesLabel}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {MORPH_COMPOUND_EXAMPLES.map((ex) => {
                  const active = compoundWord === ex.word;
                  return (
                    <Button
                      aria-pressed={active}
                      key={ex.id}
                      type="button"
                      variant="chip"
                      size="sm"
                      data-active={active}
                      onClick={() => setCompoundWord(ex.word)}
                      className="font-tamil"
                    >
                      {isTa ? ex.labelTa : ex.labelEn}
                    </Button>
                  );
                })}
              </div>
            </div>

            <div className="pt-2 border-t border-[var(--border-line)]/70 flex flex-wrap items-center justify-between gap-3">
              <div className="flex flex-wrap items-center gap-4">
                <div className="flex items-center gap-2">
                  <label
                    htmlFor="morph-compound-depth"
                    className="text-xs font-medium text-[var(--color-muted)]"
                  >
                    {copy.maxDepthLabel}
                  </label>
                  <select
                    id="morph-compound-depth"
                    value={maxDepth}
                    onChange={(e) => setMaxDepth(Number(e.target.value))}
                    className="h-9 px-2.5 rounded-lg border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                  >
                    {[1, 2, 3, 4].map((n) => (
                      <option key={n} value={n}>
                        {n}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="flex items-center gap-2">
                  <label
                    htmlFor="morph-compound-splits"
                    className="text-xs font-medium text-[var(--color-muted)]"
                  >
                    {copy.maxSplitsLabel}
                  </label>
                  <select
                    id="morph-compound-splits"
                    value={maxSplits}
                    onChange={(e) => setMaxSplits(Number(e.target.value))}
                    className="h-9 px-2.5 rounded-lg border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                  >
                    {[4, 8, 16, 32].map((n) => (
                      <option key={n} value={n}>
                        {n}
                      </option>
                    ))}
                  </select>
                </div>

                <label
                  htmlFor="morph-compound-poetic"
                  className="inline-flex items-center gap-2 text-xs text-[var(--color-mai)] cursor-pointer select-none min-h-[36px]"
                >
                  <input
                    id="morph-compound-poetic"
                    type="checkbox"
                    checked={poeticCompound}
                    onChange={(e) => setPoeticCompound(e.target.checked)}
                    className="h-4 w-4 rounded border-[var(--border-line)] accent-[var(--color-semman)] cursor-pointer"
                  />
                  <span>{copy.poeticLabel}</span>
                </label>

                {renderLexiconToggle("morph-compound-lexicon")}
              </div>

              {compoundEval.result && (
                <CopyButton
                  text={JSON.stringify(compoundEval.result, null, 2)}
                  label={copy.copyJson}
                  copiedLabel={t.actions.copied}
                  size="sm"
                />
              )}
            </div>
          </Card>

          {!ready && renderLoadingCard()}
          {ready && compoundEval.error && renderErrorBanner(compoundEval.error)}

          {ready && compoundEval.result && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <h2 className="text-sm font-semibold text-[var(--color-mai)]">
                    {copy.constituentsHeading}
                  </h2>
                  <Badge variant="terracotta">{compoundEval.result.splits.length}</Badge>
                  {compoundEval.result.truncated && (
                    <Badge variant="sandhanam">{copy.truncatedNotice}</Badge>
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-2 text-xs">
                  <span className="text-[var(--color-muted)]">{copy.wholeWordAttestedLabel}:</span>
                  <Badge
                    variant={
                      compoundEval.result.whole_word_attested === true
                        ? "terracotta"
                        : "outline"
                    }
                  >
                    {compoundEval.result.whole_word_attested === true
                      ? copy.attestedYes
                      : compoundEval.result.whole_word_attested === false
                        ? copy.attestedNo
                        : copy.attestedUnknown}
                  </Badge>
                </div>
              </div>

              {compoundEval.result.splits.length === 0 ? (
                <Card className="p-5 text-sm text-[var(--color-muted)]">
                  {copy.noCompoundSplits}
                </Card>
              ) : (
                compoundEval.result.splits.map((split, splitIdx) => (
                  <Card
                    key={`split-${splitIdx}`}
                    className="p-4 sm:p-5 space-y-4"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2 pb-2.5 border-b border-[var(--border-line)]">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="w-6 h-6 rounded-full bg-[var(--bg-raised)] border border-[var(--border-line)] text-xs font-semibold text-[var(--color-muted)] inline-flex items-center justify-center shrink-0">
                          {splitIdx + 1}
                        </span>
                        <span className="font-tamil text-base sm:text-lg font-bold text-[var(--color-mai)]">
                          {split.constituents.map((c) => c.lemma).join(" + ")}
                        </span>
                      </div>

                      {split.all_lexicon_verified && (
                        <Badge variant="terracotta">
                          <CheckCircle2 className="w-3 h-3" />
                          <span>{copy.allVerifiedBadge}</span>
                        </Badge>
                      )}
                    </div>

                    <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
                      {split.constituents.map((part, partIdx) => (
                        <div
                          key={`${part.lemma}-${part.start_unit}-${partIdx}`}
                          className="rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] p-3 space-y-2 min-w-0"
                        >
                          <div className="flex flex-wrap items-center justify-between gap-1.5">
                            <span className="text-base font-tamil font-bold text-[var(--color-mai)] break-words">
                              {part.lemma}
                            </span>
                            <div className="flex flex-wrap items-center gap-1">
                              {part.pos && <Badge variant="outline">{part.pos}</Badge>}
                              {part.lexicon_verified && (
                                <Badge variant="terracotta">{copy.lexiconVerifiedBadge}</Badge>
                              )}
                            </div>
                          </div>

                          <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--color-muted)]">
                            <span className="font-tamil">
                              {copy.surfaceLabel}:{" "}
                              <strong className="text-[var(--color-mai)]">{part.surface}</strong>
                            </span>
                            <span className="font-mono-tamil text-[11px]">
                              u{part.start_unit}..{part.end_unit} · b{part.start_byte}..{part.end_byte}
                            </span>
                          </div>

                          {part.inflection_stripped.length > 0 && (
                            <div className="flex flex-wrap items-center gap-1 pt-1 border-t border-[var(--border-line)]/70">
                              <span className="text-[11px] text-[var(--color-muted)]">
                                {copy.strippedAffixesLabel}:
                              </span>
                              {part.inflection_stripped.map((aff, aIdx) => (
                                <Badge key={`${aff}-${aIdx}`} variant="mono" className="font-tamil">
                                  -{aff}
                                </Badge>
                              ))}
                            </div>
                          )}
                        </div>
                      ))}
                    </div>

                    {split.boundaries.length > 0 && (
                      <div className="space-y-2">
                        <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
                          {copy.boundariesHeading}
                        </div>
                        <div className="flex flex-wrap gap-2">
                          {split.boundaries.map((b, bIdx) => (
                            <div
                              key={`${b.rule_id}-${bIdx}`}
                              className="px-3 py-1.5 rounded-lg border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs flex flex-wrap items-center gap-2"
                            >
                              <Badge variant="sandhanam">Nannūl {b.sutra}</Badge>
                              <code className="font-mono-tamil text-[11px] text-[var(--color-muted)]">
                                {b.rule_id}
                              </code>
                              <Badge variant={b.projectable_break ? "terracotta" : "outline"}>
                                {b.projectable_break
                                  ? `${copy.projectableBreakBadge} (u${b.break_unit}, b${b.break_byte})`
                                  : copy.fusedBoundaryBadge}
                              </Badge>
                            </div>
                          ))}
                        </div>
                      </div>
                    )}
                  </Card>
                ))
              )}
            </div>
          )}
        </TabsContent>

        {/* =============================================================== */}
        {/* TAB 4: GENERATE                                                 */}
        {/* =============================================================== */}
        <TabsContent value="generate" className="space-y-5">
          <Card className="p-4 sm:p-5 space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-sm font-semibold text-[var(--color-mai)]">
                {copy.generateHeading}
              </h2>
              {renderLexiconToggle("morph-gen-lexicon")}
            </div>

            {/* Quick Presets */}
            <div className="space-y-2">
              <div className="text-xs font-medium text-[var(--color-muted)]">
                {copy.examplesLabel}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {MORPH_GENERATE_PRESETS.map((preset) => (
                  <Button
                    key={preset.id}
                    type="button"
                    variant="chip"
                    size="sm"
                    onClick={() => handleLoadGeneratePreset(preset)}
                    className="font-tamil"
                  >
                    {isTa ? preset.labelTa : preset.labelEn}
                  </Button>
                ))}
              </div>
            </div>

            {/* Lemma & POS */}
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              <div className="space-y-1.5">
                <label
                  htmlFor="morph-gen-lemma"
                  className="block text-xs font-semibold text-[var(--color-mai)]"
                >
                  {copy.lemmaLabel}
                </label>
                <input
                  id="morph-gen-lemma"
                  type="text"
                  value={genForm.lemma}
                  onChange={(e) => updateForm({ lemma: e.target.value })}
                  placeholder={copy.lemmaPlaceholder}
                  className="w-full min-h-[44px] px-3.5 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-line)] font-tamil text-base sm:text-lg text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                />
              </div>

              <div className="space-y-1.5">
                <span className="block text-xs font-semibold text-[var(--color-mai)]">
                  {copy.posLabel}
                </span>
                <div className="grid grid-cols-3 gap-1.5">
                  {(
                    [
                      { id: "noun", label: copy.posNoun, defaultLemma: "மரம்" },
                      { id: "verb", label: copy.posVerb, defaultLemma: "படி" },
                      { id: "pronoun", label: copy.posPronoun, defaultLemma: "அது" },
                    ] as const
                  ).map((item) => {
                    const active = genForm.pos === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        onClick={() => {
                          const patch: Partial<GenerateFormState> = { pos: item.id };
                          if (!genForm.lemma.trim()) patch.lemma = item.defaultLemma;
                          if (item.id === "verb") {
                            patch.mood = genForm.mood || "finite";
                            patch.polarity = genForm.polarity || "affirmative";
                            patch.tense = genForm.tense || "past";
                            patch.png = genForm.png || "third_pl_epicene";
                          }
                          updateForm(patch);
                        }}
                        aria-pressed={active}
                        className={`min-h-[44px] px-2.5 rounded-xl border text-xs font-medium transition-colors cursor-pointer ${
                          active
                            ? "bg-[var(--color-semman-fill)] text-[#faf7f2] border-[var(--color-semman)] font-semibold"
                            : "bg-[var(--bg-canvas)] text-[var(--color-mai)] border-[var(--border-line)] hover:border-[var(--color-semman)]"
                        }`}
                      >
                        {item.label}
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>

            {/* Noun / Pronoun Features */}
            {(genForm.pos === "noun" || genForm.pos === "pronoun") && (
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3.5">
                <div className="space-y-1.5">
                  <label
                    htmlFor="morph-gen-number"
                    className="block text-xs font-semibold text-[var(--color-mai)]"
                  >
                    {copy.numberLabel}
                  </label>
                  <select
                    id="morph-gen-number"
                    value={genForm.number}
                    onChange={(e) => updateForm({ number: e.target.value })}
                    className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                  >
                    <option value="">{copy.noneOption}</option>
                    <option value="singular">{isTa ? "ஒருமை (singular)" : "Singular"}</option>
                    <option value="plural">{isTa ? "பன்மை (plural)" : "Plural"}</option>
                  </select>
                </div>

                <div className="space-y-1.5">
                  <label
                    htmlFor="morph-gen-case"
                    className="block text-xs font-semibold text-[var(--color-mai)]"
                  >
                    {copy.caseLabel}
                  </label>
                  <select
                    id="morph-gen-case"
                    value={genForm.caseTag}
                    onChange={(e) => updateForm({ caseTag: e.target.value })}
                    className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                  >
                    <option value="">{copy.noneOption}</option>
                    {CASES.map((c) => (
                      <option key={c.value} value={c.value}>
                        {isTa ? c.ta : c.en}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="space-y-1.5">
                  <label
                    htmlFor="morph-gen-postposition"
                    className="block text-xs font-semibold text-[var(--color-mai)]"
                  >
                    {copy.postpositionLabel}
                  </label>
                  <select
                    id="morph-gen-postposition"
                    value={genForm.postposition}
                    onChange={(e) => updateForm({ postposition: e.target.value })}
                    className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm font-tamil text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                  >
                    <option value="">{copy.noneOption}</option>
                    {POSTPOSITIONS.map((pp) => (
                      <option key={pp} value={pp}>
                        {pp}
                      </option>
                    ))}
                  </select>
                </div>
              </div>
            )}

            {/* Verb Features */}
            {genForm.pos === "verb" && (
              <div className="space-y-4">
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
                  <div className="space-y-1.5">
                    <label
                      htmlFor="morph-gen-verbclass"
                      className="block text-xs font-semibold text-[var(--color-mai)]"
                    >
                      {copy.verbClassLabel}
                    </label>
                    <select
                      id="morph-gen-verbclass"
                      value={genForm.verbClass}
                      onChange={(e) => updateForm({ verbClass: e.target.value })}
                      className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                    >
                      <option value="">{copy.verbClassAuto}</option>
                      {VERB_CLASSES.map((vc) => (
                        <option key={vc.value} value={vc.value}>
                          {isTa ? vc.ta : vc.en}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div className="space-y-1.5">
                    <label
                      htmlFor="morph-gen-construction"
                      className="block text-xs font-semibold text-[var(--color-mai)]"
                    >
                      {copy.constructionLabel}
                    </label>
                    <select
                      id="morph-gen-construction"
                      value={genForm.construction}
                      onChange={(e) => handleConstructionChange(e.target.value)}
                      className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                    >
                      {CONSTRUCTIONS.map((c) => (
                        <option key={c.value} value={c.value}>
                          {isTa ? c.ta : c.en}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-3 gap-3.5">
                  {genForm.construction === "non_finite" && (
                    <div className="space-y-1.5">
                      <label
                        htmlFor="morph-gen-mood"
                        className="block text-xs font-semibold text-[var(--color-mai)]"
                      >
                        {copy.moodLabel}
                      </label>
                      <select
                        id="morph-gen-mood"
                        value={genForm.mood}
                        onChange={(e) => handleNonFiniteMoodChange(e.target.value)}
                        className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                      >
                        {NON_FINITE_MOODS.map((m) => (
                          <option key={m.value} value={m.value}>
                            {isTa ? m.ta : m.en}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}

                  {genForm.construction === "defective" && (
                    <div className="space-y-1.5">
                      <label
                        htmlFor="morph-gen-def-mood"
                        className="block text-xs font-semibold text-[var(--color-mai)]"
                      >
                        {copy.moodLabel}
                      </label>
                      <select
                        id="morph-gen-def-mood"
                        value={genForm.mood}
                        onChange={(e) => updateForm({ mood: e.target.value })}
                        className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                      >
                        <option value="modal">modal</option>
                        <option value="finite">finite</option>
                        <option value="peyarecham">peyarecham</option>
                        <option value="vinaiyecham">vinaiyecham</option>
                      </select>
                    </div>
                  )}

                  {(genForm.construction === "simple_finite" ||
                    genForm.construction === "auxiliary_chain" ||
                    (genForm.construction === "participial_noun" && genForm.polarity !== "negative") ||
                    (genForm.construction === "non_finite" &&
                      (genForm.mood === "peyarecham" ||
                        (genForm.mood === "vinaiyecham" && genForm.polarity !== "negative") ||
                        genForm.mood === "conditional"))) && (
                    <div className="space-y-1.5">
                      <label
                        htmlFor="morph-gen-tense"
                        className="block text-xs font-semibold text-[var(--color-mai)]"
                      >
                        {copy.tenseLabel}
                      </label>
                      <select
                        id="morph-gen-tense"
                        value={genForm.tense}
                        onChange={(e) => updateForm({ tense: e.target.value })}
                        className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                      >
                        <option value="past">{isTa ? "இறந்த காலம் (past)" : "Past"}</option>
                        {genForm.construction !== "non_finite" && (
                          <>
                            <option value="present">{isTa ? "நிகழ்காலம் (present)" : "Present"}</option>
                            <option value="future">{isTa ? "எதிர்காலம் (future)" : "Future"}</option>
                          </>
                        )}
                        {genForm.construction === "non_finite" && genForm.mood === "peyarecham" && (
                          <>
                            <option value="present">{isTa ? "நிகழ்காலம் (present)" : "Present"}</option>
                            <option value="future">{isTa ? "எதிர்காலம் (future)" : "Future"}</option>
                          </>
                        )}
                      </select>
                    </div>
                  )}

                  {(genForm.construction === "participial_noun" ||
                    genForm.construction === "defective" ||
                    (genForm.construction === "non_finite" &&
                      (genForm.mood === "peyarecham" || genForm.mood === "vinaiyecham"))) && (
                    <div className="space-y-1.5">
                      <label
                        htmlFor="morph-gen-polarity"
                        className="block text-xs font-semibold text-[var(--color-mai)]"
                      >
                        {copy.polarityLabel}
                      </label>
                      <select
                        id="morph-gen-polarity"
                        value={genForm.polarity}
                        onChange={(e) => updateForm({ polarity: e.target.value })}
                        className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                      >
                        <option value="affirmative">{isTa ? "உடன்பாடு (affirmative)" : "Affirmative"}</option>
                        <option value="negative">{isTa ? "எதிர்மறை (negative)" : "Negative"}</option>
                      </select>
                    </div>
                  )}

                  {(genForm.construction === "simple_finite" ||
                    genForm.construction === "periphrastic_negative_maattu" ||
                    genForm.construction === "auxiliary_chain" ||
                    genForm.construction === "imperative") && (
                    <div className="space-y-1.5">
                      <label
                        htmlFor="morph-gen-png"
                        className="block text-xs font-semibold text-[var(--color-mai)]"
                      >
                        {copy.pngLabel}
                      </label>
                      <select
                        id="morph-gen-png"
                        value={genForm.png}
                        onChange={(e) => updateForm({ png: e.target.value })}
                        className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                      >
                        {(genForm.construction === "imperative"
                          ? PNG_OPTIONS.filter(
                              (p) => p.value === "second_sg" || p.value === "second_pl"
                            )
                          : PNG_OPTIONS
                        ).map((p) => (
                          <option key={p.value} value={p.value}>
                            {isTa ? p.ta : p.en}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}
                </div>

                {genForm.construction === "participial_noun" && (
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
                    <div className="space-y-1.5">
                      <label
                        htmlFor="morph-gen-nominalizer"
                        className="block text-xs font-semibold text-[var(--color-mai)]"
                      >
                        {copy.nominalizerLabel}
                      </label>
                      <select
                        id="morph-gen-nominalizer"
                        value={genForm.nominalizer}
                        onChange={(e) => {
                          const nom = NOMINALIZERS.find((n) => n.value === e.target.value);
                          updateForm({
                            nominalizer: e.target.value,
                            ...(nom ? { png: nom.png, number: nom.number } : {}),
                          });
                        }}
                        className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm font-tamil text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                      >
                        {NOMINALIZERS.map((n) => (
                          <option key={n.value} value={n.value}>
                            {n.value} ({n.png})
                          </option>
                        ))}
                      </select>
                    </div>

                    <div className="space-y-1.5">
                      <label
                        htmlFor="morph-gen-pn-case"
                        className="block text-xs font-semibold text-[var(--color-mai)]"
                      >
                        {copy.caseLabel}
                      </label>
                      <select
                        id="morph-gen-pn-case"
                        value={genForm.caseTag}
                        onChange={(e) => updateForm({ caseTag: e.target.value })}
                        className="w-full min-h-[42px] px-3 rounded-xl border border-[var(--border-line)] bg-[var(--bg-canvas)] text-xs sm:text-sm text-[var(--color-mai)] focus:outline-none focus:border-[var(--color-semman)]"
                      >
                        <option value="">{copy.noneOption}</option>
                        {CASES.map((c) => (
                          <option key={c.value} value={c.value}>
                            {isTa ? c.ta : c.en}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>
                )}

                {genForm.construction === "auxiliary_chain" && (
                  <div className="space-y-2">
                    <div className="text-xs font-semibold text-[var(--color-mai)]">
                      {copy.auxiliariesLabel}
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {AUXILIARIES.map((aux) => {
                        const active = genForm.auxiliaries.includes(aux.value);
                        return (
                          <Button
                            aria-pressed={active}
                            key={aux.value}
                            type="button"
                            variant="chip"
                            size="sm"
                            data-active={active}
                            onClick={() => toggleAuxiliary(aux.value)}
                            className="font-tamil"
                          >
                            {isTa ? aux.ta : aux.en}
                          </Button>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* Clitics (Supported across Noun, Pronoun, and Verb) */}
            <div className="space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs font-semibold text-[var(--color-mai)]">
                  {copy.cliticsLabel}
                </span>
                {genForm.clitics.length > 0 && (
                  <button
                    type="button"
                    onClick={() => updateForm({ clitics: [] })}
                    className="text-xs text-[var(--color-muted)] hover:text-[var(--color-semman)] cursor-pointer"
                  >
                    {t.actions.clear} ({genForm.clitics.join(" + ")})
                  </button>
                )}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {CLITICS.map((clitic) => {
                  const active = genForm.clitics.includes(clitic);
                  return (
                    <Button
                      aria-pressed={active}
                      key={clitic}
                      type="button"
                      variant="chip"
                      size="sm"
                      data-active={active}
                      disabled={!active && genForm.clitics.length >= 3}
                      onClick={() => toggleClitic(clitic)}
                      className="font-tamil"
                    >
                      -{clitic}
                    </Button>
                  );
                })}
              </div>
            </div>

            {/* Advanced Request JSON Override */}
            <div className="pt-2 border-t border-[var(--border-line)]/70 space-y-3">
              <button
                type="button"
                onClick={() => setShowAdvancedJson((v) => !v)}
                aria-expanded={showAdvancedJson}
                className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--color-muted)] hover:text-[var(--color-semman)] cursor-pointer"
              >
                {showAdvancedJson ? (
                  <ChevronDown className="w-3.5 h-3.5" />
                ) : (
                  <ChevronRight className="w-3.5 h-3.5" />
                )}
                <span>{copy.advancedJsonToggle}</span>
                {useCustomJson && <Badge variant="sandhanam">JSON</Badge>}
              </button>

              {showAdvancedJson && (
                <div className="space-y-2.5 p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-line)]">
                  <label
                    htmlFor="morph-gen-advanced-json"
                    className="block text-xs font-semibold text-[var(--color-mai)]"
                  >
                    {copy.advancedJsonLabel}
                  </label>
                  <Textarea
                    id="morph-gen-advanced-json"
                    value={customJsonText}
                    onChange={(e) => setCustomJsonText(e.target.value)}
                    rows={8}
                    className="font-mono-tamil text-xs bg-[var(--bg-surface)]"
                  />
                  {customJsonParseError && renderErrorBanner(customJsonParseError)}
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      type="button"
                      variant="primary"
                      size="sm"
                      onClick={handleApplyCustomJson}
                    >
                      {copy.applyAdvancedJson}
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={handleResetCustomJson}
                    >
                      {copy.resetToForm}
                    </Button>
                    <CopyButton
                      text={JSON.stringify(activeGenerateRequest, null, 2)}
                      label={copy.copyJson}
                      copiedLabel={t.actions.copied}
                      size="sm"
                    />
                  </div>
                </div>
              )}
            </div>
          </Card>

          {!ready && renderLoadingCard()}
          {ready && generateEval.error && renderErrorBanner(generateEval.error)}

          {ready && generateEval.result && (
            <Card className="p-5 sm:p-6 space-y-5">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 border-b border-[var(--border-line)]">
                <div className="space-y-1 min-w-0">
                  <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
                    {copy.generatedOutputLabel}
                  </div>
                <div className="text-2xl sm:text-3xl font-tamil font-bold text-[var(--color-semman)] break-words">
                    {generateEval.result.surface}
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-2 shrink-0">
                  <CopyButton
                    text={generateEval.result.surface}
                    label={t.actions.copy}
                    copiedLabel={t.actions.copied}
                    size="sm"
                  />
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => sendWordToAnalyze(generateEval.result!.surface)}
                  >
                    <span>{copy.sendToAnalyze}</span>
                    <ArrowRight className="w-3.5 h-3.5 ml-1" />
                  </Button>
                  <CopyButton
                    text={JSON.stringify(generateEval.result, null, 2)}
                    label={copy.copyJson}
                    copiedLabel={t.actions.copied}
                    size="sm"
                  />
                </div>
              </div>

              {generateEval.result.verb_class_used && (
                <div className="flex flex-wrap items-center gap-2 text-xs">
                  <span className="text-[var(--color-muted)]">{copy.verbClassUsedLabel}:</span>
                  <Badge variant="outline">
                    Graul {generateEval.result.verb_class_used.graul_class}
                    {generateEval.result.verb_class_used.sub_class
                      ? ` · ${generateEval.result.verb_class_used.sub_class}`
                      : ""}
                    {generateEval.result.verb_class_used.madras_class !== undefined
                      ? ` · Madras ${generateEval.result.verb_class_used.madras_class}`
                      : ""}
                  </Badge>
                  {generateEval.result.verb_class_source && (
                    <Badge variant="mono">{generateEval.result.verb_class_source}</Badge>
                  )}
                </div>
              )}

              {generateEval.result.alternatives.length > 0 && (
                <div className="space-y-2">
                  <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
                    {copy.alternativesHeading}
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {generateEval.result.alternatives.map((alt, idx) => (
                      <Badge key={`${alt}-${idx}`} variant="default" className="font-tamil text-sm px-3 py-1">
                        {alt}
                      </Badge>
                    ))}
                  </div>
                </div>
              )}

              {generateEval.result.segments.length > 0 &&
                renderSegments(generateEval.result.segments)}

              {generateEval.result.punarchi_rules &&
                generateEval.result.punarchi_rules.length > 0 && (
                  <div className="space-y-1.5 pt-1">
                    <div className="text-xs font-semibold uppercase tracking-wider text-[var(--color-muted)]">
                      {copy.punarchiRulesHeading}
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {generateEval.result.punarchi_rules.map((rule) => (
                        <Badge key={rule} variant="mono">
                          {rule}
                        </Badge>
                      ))}
                    </div>
                  </div>
                )}
            </Card>
          )}
        </TabsContent>
      </Tabs>
    </div>
  );
}
