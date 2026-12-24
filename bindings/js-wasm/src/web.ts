import init, {
  execute as nativeExecute,
  load_lexicon_pack_bytes as nativeLoadPackBytes,
} from "../pkg-web/tamil_toolkit.js";
import { createApi } from "./api.js";
import {
  createLexiconLoader,
  type LexiconPackClient as LexiconPackClientType,
} from "./lexicon-loader.js";
export { init };
export type { Uyirmei, Request, Inspection, Locale, Currency, CodecErrorPolicy, DigitStyle, DateStyle, Grouping, ExactDecimal, MixedFraction, NumericRangeEndpoint, GregorianDate, CalendarDisplayScript, CalendarDisplayDigits, CalendarDisplayStyle, CalendarProfileComparisonMoment, CalendarProfileComparisonInput, CalendarProfileComparisonResult, ThiruvalluvarYearInfo, CalendarRegion, CalendarContext, VakyaCivilContext, CalendarContextInput, CalendarProfileInfo, ThirukanithamProfileInfo, VakyaCivilProfileInfo, TamilSolarDate, CalendarDateConversion, TamilMonthInfo, TamilYearInfo, TamilYearCycleInfo, TamilSolarYearCycle, OfficialHolidayYearInfo, CalendarObservanceId, CalendarObservanceSource, CalendarObservanceEvent, CalendarObservances, AddTamilDateResult, CalendarDaylightPeriod, CalendarDaylightPeriods, LunarPhase, LunarPhaseEvent, LunarPhaseEvents, CalendarLimb, CalendarLimbs, PanchangamAt, PanchangamTransition, PanchangamDay, Ahargana, SolarTransit, VakyaSolarYear, DmsAngle, VakyaTrueSun, SymbolInfo, DetectionData, EncodingCandidate, DetectionResult, HyphenationPoint, HyphenationResult, WrapResult, RepairDiagnostics, RepairResult, RepairOptions, FoldingProfile, Olippasai, LetterQuantity, CollationProfile } from "./api.js";
export type { RasiDmsAngle, VakyaTrueMoon, VakyaLocalSunriseReduction, VakyaCara, VakyaDesantara, VakyaBhujaantara } from "./api.js";
export type { LexiconPackId, LexiconFieldAvailability, LexiconScopeState, LexiconAcceptanceKind, LexiconFormRepresentation, LexiconFormRole, LexiconComponentKind, LexiconDirectionality, LexiconEndpointKind, LexiconLookupStatus, LexiconLookupOptions, LexiconAcceptance, LexiconProvenance, LexiconScope, LexiconField, LexiconLabelField, LexiconAnnotation, LexiconForm, LexiconComponentText, LexiconExampleText, LexiconEndpoint, LexiconRelation, LexiconSense, LexiconEntry, LexiconCoverage, LexiconPackInfo, LexiconLookupResponse, LexiconPackTier, LexiconTierFilter, LexiconProfile, LexiconCategory, LexiconCompactForm, LexiconCompactSense, LexiconCompactEntry, LexiconCompactRelation, LexiconCompactPackSummary, LexiconAnnotatedEntry, LexiconQueryOptions, LexiconSearchOptions, LexiconFuzzySearchOptions, LexiconCompactLookupResult, LexiconPrefixSearchHit, LexiconPrefixSearchResult, LexiconFuzzySearchHit, LexiconFuzzySearchResult, LexiconLongestPrefixResult, LexiconRelationsResult, LexiconStatsResult, LexiconWordMeaning, LexiconWordRelationsGroup, LexiconWordSourceRef, LexiconWordDefinition, LexiconInitOptions, LexiconInitResult, LexiconSourceBucketResult, LexiconSourceRecord, LexiconSourceBucketPayload, LexiconSourceLookupResult } from "./api.js";
export { calendarDefinitions } from "./api.js";
export type { StopwordProfile, TokenizationSpan, WordToken } from "./api.js";
export type { MorphVerbClass, MorphFeatures, MorphSpan, MorphSegment, MorphAnalysis, MorphCompoundConstituent, MorphCompoundBoundary, MorphCompoundSplit, MorphOptions, MorphAnalyzeOptions, MorphCompoundOptions, MorphGenerateRequest, MorphStemResult, MorphAnalyzeResult, MorphSplitCompoundResult, MorphGenerateResult } from "./api.js";
export type { PunarchiProfile, PunarchiChapter, PunarchiRelation, PunarchiAlterationKind, PunarchiContext, PunarchiDerivationStep, PunarchiJoinAlternative, PunarchiJoinResult, PunarchiSplitCandidate, PunarchiSutraInventoryEntry } from "./api.js";
export {
  DEFAULT_LEXICON_MANIFEST_URL,
  filterManifestPacks,
  createLexiconLoader,
  type LexiconPackManifestEntry,
  type LexiconPackManifest,
  type MountLexiconProgress,
  type MountLexiconResult,
  type LexiconRuntimeAdapter,
  type MountLexiconOptions,
  type LexiconPackClientOptions,
  type LexiconPackClientStatus,
  matchesLexiconPackChecksum,
} from "./lexicon-loader.js";
export type LexiconPackClient = LexiconPackClientType;
const api = createApi(nativeExecute, nativeLoadPackBytes);
const lexiconLoader = createLexiconLoader(api);
export const mountLexiconFromUrl = lexiconLoader.mountLexiconFromUrl;
export const LexiconPackClient = lexiconLoader.LexiconPackClient;
export const { execute, morphStem, morphAnalyze, morphSplitCompound, morphGenerate, tokenize_words, segment_sentences, get_letters, normalize_nfc, normalize_nfd, repair_tamil_text, fold_for_search, split_uyirmei, compose_uyirmei, inspect_tamil_string, classify_quantity, baseline_maathirai, is_kuril, is_nedil, is_mei, is_otru, is_aytham, get_cognate, are_cognates, get_olippasai, compare, sort_words, sort_key, search_key, folded_search_key, to_words, format_currency, currency_to_words, bamini_to_unicode, unicode_to_bamini, anjal_bytes_to_unicode, unicode_to_anjal_bytes, tam_bytes_to_unicode, unicode_to_tam_bytes, tab_bytes_to_unicode, unicode_to_tab_bytes, tscii_bytes_to_unicode, unicode_to_tscii_bytes, lt_tm_codes_to_unicode, lt_tm_text_to_unicode, unicode_to_lt_tm_codes, unicode_to_lt_tm_text, vanavil_codes_to_unicode, vanavil_text_to_unicode, unicode_to_vanavil_codes, unicode_to_vanavil_text, senthamil_codes_to_unicode, senthamil_text_to_unicode, unicode_to_senthamil_codes, unicode_to_senthamil_text, shree_tam_codes_to_unicode, shree_tam_text_to_unicode, unicode_to_shree_tam_codes, unicode_to_shree_tam_text, softview_codes_to_unicode, softview_text_to_unicode, unicode_to_softview_codes, unicode_to_softview_text, tbo_codes_to_unicode, tbo_text_to_unicode, unicode_to_tbo_codes, unicode_to_tbo_text, unicode_to_braille, braille_to_unicode, detect_encoding, detectEncoding, detect_and_decode, detectAndDecode, format_fraction, fraction_to_words, fraction_symbol, format_date, convert_digits, parse_decimal, format_decimal, decimal_to_words, ordinal_to_words, digit_sequence_to_words, format_currency_decimal, currency_decimal_to_words, parse_fraction_symbol, symbol_info, format_mixed_fraction, parse_mixed_fraction, mixed_fraction_to_words, words_to_number, transliterate, transliterate_schemes, transliterate_suggest, format_traditional_integer, parse_traditional_integer, parse_percent, format_percent, ratio_to_percent, percent_to_ratio, format_numeric_range, validate_gregorian_date, parse_gregorian_date, weekday, add_gregorian_date, date_difference, date_interval, vakya_solar_transits, vakya_true_sun_from_mesha_elapsed, calendar_profile_info, gregorian_to_tamil_date, tamil_to_gregorian_date, tamil_month_info, tamil_year_info, tamil_year_cycle_info, calendar_official_holidays, calendar_observances, add_tamil_date, panchangam_at, panchangam_day, lunar_phase_events, calendar_daylight_periods, format_tamil_date, calendar_display_info, compare_calendar_profiles, thiruvalluvar_year_info, hyphenate_word, hyphenation_points, hyphenate_text, wrap_text, lexicon_lookup, lexicon_packs, lexicon_init, lexicon_load_pack_bytes, lexicon_load_pack, lexicon_unload_pack, lexicon_stats, lexicon_define, lexicon_query, lexicon_search, lexicon_search_english, lexiconSearchEnglish, lexicon_fuzzy_search, lexicon_longest_prefix, lexicon_relations, lexicon_source_bucket, lexicon_source_lookup, punarchi_join, punarchi_split_candidates, punarchi_rules } = api;
const calendarApi = api;
export const vakya_true_moon_from_kali_day = calendarApi.vakya_true_moon_from_kali_day;
export const vakya_reduce_to_local_true_sunrise = calendarApi.vakya_reduce_to_local_true_sunrise;
export const vakya_cara_from_sayana_sun = calendarApi.vakya_cara_from_sayana_sun;
export const vakya_desantara_from_yojana_distance = calendarApi.vakya_desantara_from_yojana_distance;
export const vakya_bhujaantara_from_true_sun = calendarApi.vakya_bhujaantara_from_true_sun;
