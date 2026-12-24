import 'dart:convert';
import 'dart:io';
import 'package:tamil_toolkit/tamil_toolkit.dart';
import 'package:test/test.dart';

String inferCompiledProfile(List<Map<String, dynamic>> packs) {
  if (packs.isEmpty) return 'default';
  if (packs.length == 1 &&
      packs.single['id'] == 'core' &&
      packs.single['available'] == true) {
    return 'core';
  }
  if (packs.length == 3 &&
      packs[0]['id'] == 'core' &&
      packs[1]['id'] == 'names_taxa' &&
      packs[2]['id'] == 'regional' &&
      packs.every((pack) => pack['available'] == true)) {
    return 'full';
  }
  throw StateError('Unsupported compiled Dart lexicon packs: $packs');
}

void checkGoldenRow(TamilToolkit tamil, Map<String, dynamic> row) {
  if (row.containsKey('expected_error')) {
    expect(
        () => tamil.execute(vectorRequest(row)),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          row['expected_error'],
        )));
  } else {
    expect(tamil.execute(vectorRequest(row)), equals(row['expected']));
  }
}

void main() {
  final root = Directory('../..').absolute.path;
  final extension =
      Platform.isWindows ? 'dll' : (Platform.isMacOS ? 'dylib' : 'so');
  final prefix = Platform.isWindows ? '' : 'lib';
  final tamil =
      TamilToolkit('$root/target/debug/${prefix}tamil_toolkit_ffi.$extension');
  test('tokenizer convenience methods preserve exact source spans', () {
    final fixture = File('$root/tests/golden/tokenize_v01.jsonl')
        .readAsLinesSync()
        .map((line) => jsonDecode(line) as Map<String, dynamic>)
        .firstWhere((row) => row['id'] == 'tokenize_decomposed_mixed');
    final text = fixture['input']['text'] as String;
    final bytes = utf8.encode(text);
    final token = tamil.tokenizeWords(text)[1];
    expect(token.text, utf8.decode(bytes.sublist(2, 11)));
    expect((token.startByte, token.endByte), (2, 11));
    expect((token.startUnit, token.endUnit), (2, 3));
    expect(token.kind, TokenKind.word);
    final span = tamil.segmentSentences(text).first;
    expect(span.text, utf8.decode(bytes.sublist(span.startByte, span.endByte)));
    expect(
      () => tamil.tokenizeWords(text, stopwordProfile: 'unknown'),
      throwsA(isA<ArgumentError>().having(
        (error) => error.message,
        'message',
        'unsupported stopword profile',
      )),
    );
  });
  final compiledProfile = inferCompiledProfile(tamil.lexiconPacks());
  final envProfile = Platform.environment['TAMIL_LEXICON_PROFILE'];
  if (envProfile != null) {
    if (envProfile != 'default' &&
        envProfile != 'core' &&
        envProfile != 'full') {
      throw StateError(
          'Unsupported TAMIL_LEXICON_PROFILE=$envProfile (expected default, core, or full)');
    }
    if (envProfile != compiledProfile) {
      throw StateError(
          'TAMIL_LEXICON_PROFILE=$envProfile does not match compiled Dart FFI profile $compiledProfile');
    }
  }
  final profile = envProfile ?? compiledProfile;
  final golden = '$root/tests/golden';
  final manifest = jsonDecode(File('$golden/manifest.json').readAsStringSync());
  if (manifest['version'] != 1) throw StateError('Unsupported golden manifest');
  final ids = <String>{};
  final files = <String>{};
  final includePlanned =
      (Platform.environment['TAMIL_GOLDEN_INCLUDE_PLANNED'] ?? '')
          .split(',')
          .map((name) => name.trim())
          .where((name) => name.isNotEmpty)
          .toSet();
  var count = 0;
  var plannedReviewCount = 0;
  final morphologyRows = <Map<String, dynamic>>[];
  var coreProfileCount = 0;
  var fullProfileCount = 0;
  var hasDeclaredFull = false;
  var excludedProfileCount = 0;
  Map<String, dynamic>? wordCase;
  Map<String, dynamic>? keyCase;
  Map<String, dynamic>? numeralCase;
  Map<String, dynamic>? codecWord;
  Map<String, dynamic>? codecPreserved;
  Map<String, dynamic>? encoderWord;
  Map<String, dynamic>? encoderNfd;
  Map<String, dynamic>? encoderCollision;
  final moneyCases = <Map<String, dynamic>>[];
  final formatCases = <Map<String, dynamic>>[];
  for (final suite in manifest['suites']) {
    if (!files.add(suite['file'] as String)) {
      throw StateError('Duplicate suite');
    }
    if (!['active', 'planned'].contains(suite['status'])) {
      throw StateError('Unknown status');
    }
    final requiredProfile = suite['required_profile'] as String?;
    if (requiredProfile != null &&
        requiredProfile != 'default' &&
        requiredProfile != 'core' &&
        requiredProfile != 'full') {
      throw StateError(
          'Invalid required_profile $requiredProfile in ${suite['file']}');
    }
    if (suite['status'] == 'active' && requiredProfile == 'full') {
      hasDeclaredFull = true;
    }
    final lines = File('$golden/${suite['file']}').readAsLinesSync();
    if (suite['status'] == 'active' && lines.isEmpty) {
      throw StateError('Empty active suite');
    }
    if (suite['status'] == 'planned' &&
        includePlanned.contains(suite['file']) &&
        requiredProfile != null &&
        requiredProfile != profile) {
      throw StateError(
          'Planned suite ${suite['file']} requires profile $requiredProfile, cannot run under $profile');
    }
    var excludedSuiteRows = 0;
    for (final line in lines) {
      final row = jsonDecode(line) as Map<String, dynamic>;
      if (row['id'] == 'collate_words_basic') wordCase = row;
      if (row['id'] == 'collate_key_001') keyCase = row;
      if (row['id'] == 'num_014') numeralCase = row;
      if (row['id'] == 'codec_word_000_tn_strict') codecWord = row;
      if (row['id'] == 'codec_joiner_boundary_0') codecPreserved = row;
      if (row['id'] == 'encode_word_000_tn') encoderWord = row;
      if (row['id'] == 'encode_collision_000_tn') encoderCollision = row;
      if (encoderNfd == null &&
          (row['id'] as String).startsWith('encode_mapping_') &&
          (row['id'] as String).endsWith('_tn_nfd')) {
        encoderNfd = row;
      }
      if (['format_currency', 'currency_to_words'].contains(row['op']) &&
          row.containsKey('expected')) {
        moneyCases.add(row);
      }
      if ([
            'format_fraction',
            'fraction_to_words',
            'fraction_symbol',
            'format_date'
          ].contains(row['op']) &&
          row.containsKey('expected')) {
        formatCases.add(row);
      }
      if (!ids.add(row['id'] as String)) {
        throw StateError('Duplicate golden ID');
      }
      if (suite['status'] == 'planned' &&
          !includePlanned.contains(suite['file'])) {
        continue;
      }
      if (suite['status'] == 'active' &&
          requiredProfile != null &&
          requiredProfile != profile) {
        excludedSuiteRows++;
        continue;
      }
      if (!(suite['operations'] as List).contains(row['op'])) {
        throw StateError('Undeclared operation');
      }
      if (row.containsKey('expected') == row.containsKey('expected_error')) {
        throw StateError('Require exactly one outcome');
      }
      if (row.containsKey('expected_error') &&
          (row['expected_error'] is! String ||
              (row['expected_error'] as String).isEmpty)) {
        throw StateError('Invalid expected error');
      }
      if (suite['status'] == 'planned') {
        plannedReviewCount++;
      } else {
        count++;
        if (requiredProfile == 'core') coreProfileCount++;
        if (requiredProfile == 'full') fullProfileCount++;
      }
      if (suite['file'] == 'morph_v01.jsonl') {
        morphologyRows.add(row);
      } else {
        test(row['id'] as String, () => checkGoldenRow(tamil, row));
      }
    }
    if (excludedSuiteRows > 0) {
      excludedProfileCount += excludedSuiteRows;
      stdout.writeln(
          'PROFILE_EXCLUDED ${suite['file']}: requires profile $requiredProfile (active profile $profile; $excludedSuiteRows vectors excluded)');
    }
  }
  final onDisk = Directory(golden)
      .listSync()
      .whereType<File>()
      .where((f) => f.path.endsWith('.jsonl'))
      .map((f) => f.uri.pathSegments.last)
      .toSet();
  if (files.length != onDisk.length || !files.containsAll(onDisk)) {
    throw StateError('Unregistered suite');
  }
  if (count == 0) {
    throw StateError('No active golden vectors');
  }
  if (profile == 'core') {
    if (coreProfileCount == 0) {
      throw StateError(
          'Selected core profile must execute required_profile=core active golden vectors');
    }
    if (excludedProfileCount != 0) {
      throw StateError(
          'Selected core profile unexpectedly excluded $excludedProfileCount active vectors');
    }
  } else if (profile == 'full' && hasDeclaredFull && fullProfileCount == 0) {
    throw StateError(
        'Selected full profile must execute required_profile=full active golden vectors');
  }
  stdout.writeln(
      'Dart selected $count active golden vectors for profile $profile (excluded $excludedProfileCount active vectors requiring other profiles).');
  if (plannedReviewCount > 0) {
    stdout.writeln(
        'PRE-ACTIVATION REVIEW executed $plannedReviewCount selected planned vectors; they are not active parity coverage.');
  }
  if (morphologyRows.isNotEmpty) {
    group('morphology with mounted v2 evidence', () {
      const fixtureId = 'morph_v01_fixture';
      setUpAll(() {
        final pack =
            File('$root/tests/fixtures/morph-v0.1/morph_v01_fixture.tlpack');
        final summary = tamil.lexiconLoadPackBytes(pack.readAsBytesSync());
        expect(summary['pack_id'], fixtureId);
        expect(summary['index_format_version'], 2);
      });
      tearDownAll(() => tamil.lexiconUnloadPack(fixtureId));
      for (final row in morphologyRows) {
        test(row['id'] as String, () => checkGoldenRow(tamil, row));
      }
    });
  }
  test('invalid operation crosses C ABI as an error', () {
    expect(() => tamil.execute({'op': 'unknown', 'input': ''}),
        throwsArgumentError);
  });
  test('morphology typed wrappers preserve dispatcher output and errors', () {
    final stem = tamil.morphStem('மரங்களிலும்', useLexicon: false);
    expect(
        stem,
        tamil.execute({
          'op': 'morph_stem',
          'input': {'word': 'மரங்களிலும்', 'use_lexicon': false},
        }));
    expect(
      tamil.morphAnalyze('படித்தார்கள்', useLexicon: false),
      tamil.execute({
        'op': 'morph_analyze',
        'input': {'word': 'படித்தார்கள்', 'use_lexicon': false},
      }),
    );
    expect(
      tamil.morphSplitCompound('மலர்க்கொத்து', useLexicon: false),
      tamil.execute({
        'op': 'morph_split_compound',
        'input': {'word': 'மலர்க்கொத்து', 'use_lexicon': false},
      }),
    );
    const features = <String, Object?>{
      'number': 'plural',
      'case': 'locative',
      'clitics': ['உம்'],
    };
    expect(
      tamil.morphGenerate('மரம்', 'noun', features, useLexicon: false),
      tamil.execute({
        'op': 'morph_generate',
        'input': {
          'lemma': 'மரம்',
          'pos': 'noun',
          'features': features,
          'use_lexicon': false,
        },
      }),
    );
    expect(
      () => tamil.morphGenerate('மரம்', 'noun', const {'tense': 'past'},
          useLexicon: false),
      throwsArgumentError,
    );
  });
  test('collation convenience APIs', () {
    final words = wordCase!;
    final key = keyCase!;
    expect(tamil.sortWords((words['input'] as List).cast<String>()),
        equals(words['expected']));
    expect(tamil.sortKey(key['input'] as String), equals(key['expected']));
    expect(tamil.searchKey(key['input'] as String), equals(key['expected']));
    expect(tamil.compare(key['input'] as String, key['input'] as String), 0);
  });
  test('numeral convenience APIs', () {
    expect(tamil.toWords(1025, locale: 'SL'), numeralCase!['expected']);
    for (final row in moneyCases) {
      final input = row['input'] as Map<String, dynamic>;
      final amount = (input['amount_minor'] as num).toInt();
      final currency = input['currency'] as String;
      final locale = input['locale'] as String? ?? 'TN';
      final result = row['op'] == 'format_currency'
          ? tamil.formatCurrency(amount, currency, locale: locale)
          : tamil.currencyToWords(amount, currency, locale: locale);
      expect(result, row['expected']);
    }
    expect(() => tamil.formatCurrency(1, 'ZZZ'), throwsArgumentError);
  });
  test('codec convenience API', () {
    final word = codecWord!;
    final preserved = codecPreserved!;
    final input = preserved['input'] as Map<String, dynamic>;
    expect(tamil.baminiToUnicode((word['input'] as Map)['text'] as String),
        word['expected']);
    expect(
        tamil.baminiToUnicode(input['text'] as String,
            errors: input['errors'] as String),
        preserved['expected']);
    expect(() => tamil.baminiToUnicode('*'), throwsArgumentError);
    expect(() => tamil.baminiToUnicode('f', errors: 'ignore'),
        throwsArgumentError);
  });
  test('encoder convenience API', () {
    final word = encoderWord!;
    final nfd = encoderNfd!;
    final collision = encoderCollision!;
    final text = (word['input'] as Map)['text'] as String;
    final encoded = tamil.unicodeToBamini(text);
    expect(encoded, word['expected']);
    expect(tamil.baminiToUnicode(encoded), tamil.normalizeNfc(text));
    expect(tamil.unicodeToBamini((nfd['input'] as Map)['text'] as String),
        nfd['expected']);
    expect(
        () => tamil
            .unicodeToBamini((collision['input'] as Map)['text'] as String),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          collision['expected_error'],
        )));
  });
  test('Anjal byte convenience APIs', () {
    expect(tamil.anjalBytesToUnicode([0x8d]), '\u0b95');
    expect(tamil.unicodeToAnjalBytes('\u0b95'), [0x8d]);
    expect(() => tamil.anjalBytesToUnicode([0xe5]), throwsArgumentError);
  });
  test('TAM byte convenience APIs', () {
    expect(tamil.tamBytesToUnicode([0x41]), '\u0b95\u0bbf');
    expect(tamil.unicodeToTamBytes('\u0b95\u0bbf'), [0x41]);
    expect(() => tamil.unicodeToTamBytes('A'), throwsArgumentError);
  });
  test('TAB byte convenience APIs', () {
    expect(tamil.tabBytesToUnicode([0xe8, 0xa4]), '\u0b95\u0bbf');
    expect(tamil.unicodeToTabBytes('\u0b95\u0bbf'), [0xe8, 0xa4]);
    expect(() => tamil.tabBytesToUnicode([0x98]), throwsArgumentError);
  });
  test('TSCII byte convenience API', () {
    expect(tamil.tsciiBytesToUnicode([0xba, 0xa2, 0xc5, 0xfd]),
        '\u0b9a\u0bbf\u0bb5\u0ba9\u0bcd');
    expect(tamil.unicodeToTsciiBytes('\u0b87'), [0xfe]);
    expect(() => tamil.tsciiBytesToUnicode([65, 255]), throwsArgumentError);
  });
  test('Vanavil convenience APIs', () {
    expect(tamil.vanavilCodesToUnicode([0x006a, 0x00e4, 0x0153]),
        '\u0ba4\u0bae\u0bbf\u0bb4\u0bcd');
    expect(tamil.vanavilTextToUnicode('j\u00e4\u0153'),
        '\u0ba4\u0bae\u0bbf\u0bb4\u0bcd');
    expect(tamil.unicodeToVanavilCodes('\u0ba4\u0bae\u0bbf\u0bb4\u0bcd'),
        [0x006a, 0x00e4, 0x0153]);
    expect(tamil.unicodeToVanavilText('\u0ba4\u0bae\u0bbf\u0bb4\u0bcd'),
        'j\u00e4\u0153');
    expect(() => tamil.unicodeToVanavilText('\u0bb6\u0bcd\u0bb0\u0bc0'),
        throwsArgumentError);
  });
  test('fraction and date convenience APIs', () {
    for (final row in formatCases) {
      final input = row['input'] as Map<String, dynamic>;
      final locale = input['locale'] as String? ?? 'TN';
      final digits = input['digits'] as String? ?? 'latin';
      final result = switch (row['op']) {
        'format_fraction' => tamil.formatFraction(
            (input['numerator'] as num).toInt(),
            (input['denominator'] as num).toInt(),
            digits: digits),
        'fraction_to_words' => tamil.fractionToWords(
            (input['numerator'] as num).toInt(),
            (input['denominator'] as num).toInt(),
            locale: locale),
        'fraction_symbol' => tamil.fractionSymbol(
            (input['numerator'] as num).toInt(),
            (input['denominator'] as num).toInt()),
        'format_date' => tamil.formatDate((input['year'] as num).toInt(),
            (input['month'] as num).toInt(), (input['day'] as num).toInt(),
            locale: locale,
            style: input['style'] as String? ?? 'long',
            digits: digits),
        _ => throw StateError('Undeclared format API'),
      };
      expect(result, row['expected']);
    }
    expect(() => tamil.formatFraction(1, 0), throwsArgumentError);
    expect(() => tamil.formatDate(2023, 2, 29), throwsArgumentError);
  });
  test('exact numeral and Gregorian convenience APIs', () {
    final value = tamil.parseDecimal('12.3400', 'latin');
    expect(value, {'negative': false, 'coefficient': '123400', 'scale': 4});
    expect(tamil.formatDecimal(value), '12.3400');
    expect(tamil.formatDecimal(value, digits: 'tamil'),
        '\u0be7\u0be8.\u0be9\u0bea\u0be6\u0be6');
    expect(
        tamil.decimalToWords('12.03', 'latin'),
        endsWith(
          '\u0baa\u0bc1\u0bb3\u0bcd\u0bb3\u0bbf \u0baa\u0bc2\u0b9c\u0bcd\u0baf\u0bae\u0bcd \u0bae\u0bc2\u0ba9\u0bcd\u0bb1\u0bc1',
        ));
    expect(tamil.ordinalToWords(21), isNotEmpty);
    expect(tamil.digitSequenceToWords('0071', 'latin').split(' ').length, 4);
    expect(tamil.formatCurrencyDecimal('123.45', 'latin', 'LKR'), 'LKR 123.45');
    expect(tamil.parseFractionSymbol('-\u{11fd1}'),
        {'numerator': -1, 'denominator': 2});
    expect(tamil.symbolInfo('\u{11fd1}')['canonical_alternative'], 73681);
    final mixed = tamil.formatMixedFraction(
        negative: false, whole: 5, numerator: 2, denominator: 4);
    expect(tamil.parseMixedFraction(mixed, 'latin'), {
      'negative': false,
      'whole': 5,
      'numerator': 1,
      'denominator': 2,
    });
    expect(
        tamil.mixedFractionToWords(
            negative: false, whole: 1, numerator: 1, denominator: 2),
        '\u0b92\u0ba9\u0bcd\u0bb1\u0bb0\u0bc8');
    expect(
        tamil.wordsToNumber(tamil.toWords(100001, locale: 'SL'), locale: 'SL'),
        100001);
    expect(tamil.formatCurrency(10000021, 'SGD'), 'SGD 100,000.21');
    final traditional = tamil.formatTraditionalInteger(1234567);
    expect(tamil.parseTraditionalInteger(traditional), 1234567);
    expect(tamil.parsePercent('12.50%', 'latin'), {
      'negative': false,
      'coefficient': '1250',
      'scale': 2,
    });
    expect(
        tamil.ratioToPercent(
            {'negative': false, 'coefficient': '125', 'scale': 3}),
        {
          'negative': false,
          'coefficient': '125',
          'scale': 1,
        });
    expect(
        tamil.formatNumericRange(
          {'type': 'fraction', 'numerator': 1, 'denominator': 4},
          {
            'type': 'decimal',
            'value': {'negative': false, 'coefficient': '5', 'scale': 0}
          },
          startInclusive: false,
          endInclusive: true,
          separator: ' to ',
        ),
        '(1/4 to 5]');
    expect(tamil.weekday(2024, 1, 1), 'monday');
    expect(
        tamil.addGregorianDate(2024, 1, 31, 'months', 1, overflow: 'clamp'), {
      'year': 2024,
      'month': 2,
      'day': 29,
    });
    expect(
        tamil.dateDifference(
          {'year': 2024, 'month': 2, 'day': 28},
          {'year': 2024, 'month': 3, 'day': 1},
        ),
        2);
    expect(tamil.dateInterval('2024-02-28', '2024-03-01')['inclusive_days'], 3);
  });
  test('historical Vakyakarana solar convenience APIs', () {
    final year = tamil.vakyaSolarTransits(1890);
    expect(year['ahargana'],
        {'days': 1851494, 'nadi': 6, 'vinadi': 15, 'weekday': 'Saturday'});
    expect((year['transits'] as List).first, {
      'rasi': 'vrishabha',
      'day_field': 4,
      'weekday': 'Tuesday',
      'nadi': 1,
      'vinadi': 47,
    });
    final sun = tamil.vakyaTrueSunFromMeshaElapsed(180, 19, 41);
    expect(sun['true_sun'], {'degrees': 173, 'minutes': 28, 'seconds': 33});
    final moon = tamil.vakyaTrueMoonFromKaliDay(1844004);
    expect(moon['moon_vakya_number'], 154);
    expect(moon['uncorrected_true_moon'],
        {'rasi': 4, 'degrees': 11, 'minutes': 14, 'seconds': 1});
    expect(moon['true_moon'],
        {'rasi': 4, 'degrees': 11, 'minutes': 17, 'seconds': 32});
    final localSunrise = tamil.vakyaReduceToLocalTrueSunrise(
      truePosition: {'rasi': 4, 'degrees': 11, 'minutes': 17, 'seconds': 32},
      dailyMotion: {'degrees': 14, 'minutes': 12, 'seconds': 0},
      caraHalfVinadiTenths: 130,
      desantaraVinadiTenths: -266,
      bhujaantaraVinadiTenths: -210,
    );
    expect(localSunrise['correction_arcseconds'], -491);
    expect(localSunrise['local_true_position'], {
      'rasi': 4,
      'degrees': 11,
      'minutes': 9,
      'seconds': 21,
    });
    final cara = tamil.vakyaCaraFromSayanaSun(
      sayanaSun: {'rasi': 4, 'degrees': 22, 'minutes': 30, 'seconds': 0},
      equinoctialShadowTenths: 30,
    );
    expect(cara['bhuja'], {
      'rasi': 1,
      'degrees': 7,
      'minutes': 30,
      'seconds': 0,
    });
    expect(cara['cara_vinadi_tenths'], -720);
    final desantara = tamil.vakyaDesantaraFromYojanaDistance(244);
    expect(desantara['desantara_vinadi_tenths'], -266);
    final bhujaantara = tamil.vakyaBhujaantaraFromTrueSun(
      sunRasi: 5,
      sunRasiProgressArcseconds: 84513,
    );
    expect(bhujaantara['bhujaantara_vinadi_tenths'], -210);
  });
  test('Thirukanitham typed calendar APIs', () {
    const context = CalendarContext(
      region: 'TN',
      latitudeMicrodegrees: 13087840,
      longitudeMicrodegrees: 80278470,
      elevationMeters: 14,
      timeZone: 'Asia/Kolkata',
    );
    final date = {'year': 2026, 'month': 11, 'day': 1};
    expect(
      tamil.calendarProfileInfo()['definition_id'],
      'thirukanitham-astro-2.0.0-lahiri-p03-apparent-v2',
    );
    final converted = tamil.gregorianToTamilDate(date, context);
    expect(converted['tamil_date'], {
      'solar_year': 2026,
      'month': 7,
      'month_name': 'Aippasi',
      'day': 15,
    });
    expect(
      tamil.tamilToGregorianDate(
        const TamilSolarDate(solarYear: 2026, month: 7, day: 15),
        context,
      )['gregorian_date'],
      date,
    );
    expect(tamil.tamilMonthInfo(2026, 7, context)['days'], 30);
    final year = tamil.tamilYearInfo(2025, context);
    expect(year['days'], 365);
    expect(year['months'], hasLength(12));
    expect((year['year_cycle'] as Map)['cycle_name'], 'Visvavasu');
    expect(tamil.tamilYearCycleInfo(2024, context)['cycle_name'], 'Krodhi');
    expect(
      tamil.addTamilDate(
        const TamilSolarDate(solarYear: 2025, month: 1, day: 1),
        'days',
        1,
        context,
      )['gregorian_date'],
      {'year': 2025, 'month': 4, 'day': 15},
    );
    final instant = tamil.panchangamAt(1793514600, context);
    expect(instant.limbs.tithi.name, 'Saptami');
    expect(instant.vara, 'Sunday');
    final day = tamil.panchangamDay(date, context);
    expect(day.sunriseMinuteOfDay, 362);
    expect(day.transitions, hasLength(5));
    final periods = tamil.calendarDaylightPeriods(date, context);
    expect(
      (periods['intervals'] as List).map((period) => (period as Map)['period']),
      ['yamagandam', 'kuligai', 'rahukalam'],
    );
  });
  test('named observance convenience API', () {
    const context = CalendarContext(
      region: 'TN',
      latitudeMicrodegrees: 13087840,
      longitudeMicrodegrees: 80278470,
      elevationMeters: 14,
      timeZone: 'Asia/Kolkata',
    );
    final result = tamil.calendarObservances(2026, context);
    expect(result['rule_set_id'], 'thirukanitham-tamil-named-observances-v1');
    expect(result['source_compatibility'], 'publisher_equivalence_not_claimed');
    expect(result['supported_event_ids'], contains('amavasya_tithi_day'));
    expect(result['events'], isNotEmpty);
  });
  test('bounded Vakyakarana civil APIs', () {
    const definition =
        'vakyakarana-1962-laghuprakashika-civil-ujjain-mean-sunrise-v1';
    const context = VakyaCivilContext(timeZone: 'Asia/Kolkata');
    final date = {'year': 1947, 'month': 10, 'day': 11};
    expect(tamil.calendarProfileInfo(definitionId: definition)['day_boundary'],
        'ujjain_mean_sunrise');
    final converted = tamil.gregorianToTamilDate(
      date,
      context,
      definitionId: definition,
    );
    expect(converted['tamil_date'], {
      'solar_year': 1947,
      'month': 6,
      'month_name': 'Purattasi',
      // docs/specs/calendar-vakya-civil-v1.md: the 24th ends at the mean sunrise of 11 October.
      'day': 25,
    });
    expect(
      tamil.tamilToGregorianDate(
        const TamilSolarDate(solarYear: 1947, month: 6, day: 25),
        context,
        definitionId: definition,
      )['gregorian_date'],
      date,
    );
    expect(
        tamil.tamilMonthInfo(1947, 6, context,
            definitionId: definition)['days'],
        31);
    final year = tamil.tamilYearInfo(1947, context, definitionId: definition);
    expect(year['days'], 365);
    expect(year['months'], hasLength(12));
    expect(year['reference_station'], 'ujjain');
    expect((year['year_cycle'] as Map)['cycle_name'], 'Sarvajit');
    expect(
      tamil.tamilYearCycleInfo(1947, context,
          definitionId: definition)['cycle_index'],
      21,
    );
    expect(
      tamil.addTamilDate(
        const TamilSolarDate(solarYear: 1947, month: 6, day: 25),
        'days',
        1,
        context,
        definitionId: definition,
      )['gregorian_date'],
      {'year': 1947, 'month': 10, 'day': 12},
    );
    final at =
        tamil.panchangamAt(-701391788, context, definitionId: definition);
    expect(at.limbs.tithi.name, 'Dwadashi');
    expect(at.referenceStation, 'ujjain');
    final day = tamil.panchangamDay(date, context, definitionId: definition);
    expect(day.sunriseMinuteOfDay, 387);
    expect(day.sunsetMinuteOfDay, isNull);
    expect(day.sunsetStatus,
        'unavailable_source_bhujaantara_interpolation_unresolved');
  });
  test('detection accepts font codes', () {
    // tests/golden/codec_detection.jsonl: detect_and_decode_lt_tm_codes.
    const codes = [106, 196, 339, 32, 116, 104, 339, 102, 32, 116, 115, 174, 102];
    expect(tamil.detectEncoding(codes).encoding, 'lt-tm-cid-v1');
    expect(tamil.detectAndDecode(codes),
        '\u0ba4\u0bae\u0bbf\u0bb4\u0bcd \u0bb5\u0bbe\u0bb4\u0bcd\u0b95 \u0bb5\u0bb3\u0bb0\u0bcd\u0b95');
  });
  test('hyphenation defaults come from Rust', () {
    // docs/specs/hyphen-v0.1.md section 2: 3/3 margins leave words under six letters whole.
    const word = '\u0ba4\u0bae\u0bbf\u0bb4\u0bcd\u0ba8\u0bbe\u0b9f\u0bc1';
    const broken = '\u0ba4\u0bae\u0bbf\u0bb4\u0bcd\u00ad\u0ba8\u0bbe\u0b9f\u0bc1';
    expect(tamil.hyphenateWord(word)['hyphenated'], word);
    expect(tamil.hyphenationPoints(word), isEmpty);
    expect(tamil.hyphenateText(word), word);
    expect(tamil.wrapText(word, 4)['broken_words_count'], 0);
    expect(tamil.hyphenateWord(word, leftMin: 2, rightMin: 2)['hyphenated'], broken);
    expect(tamil.hyphenateText(word, leftMin: 2, rightMin: 2), broken);
    expect(tamil.wrapText(word, 4, leftMin: 2, rightMin: 2)['broken_words_count'], 1);
  });
  test('official annual holiday schedules', () {
    final tn = tamil.calendarOfficialHolidays('TN', 2025);
    expect(tn['source_sha256'], isNull);
    expect(tn['holidays'], hasLength(24));
    expect((tn['holidays'] as List)[1]['name'], 'Pongal');
    final sl = tamil.calendarOfficialHolidays('SL', 2027);
    expect(sl['source_sha256'],
        '9071010e6d253e72aee4cdd40057cebc2dfc98e45e713de65ceb9d209cb09eb9');
    expect(sl['holidays'], hasLength(25));
  });
  test('Tamil script display and explicit profile comparison', () {
    const thirukanitham = CalendarContext(
      region: 'TN',
      latitudeMicrodegrees: 13087840,
      longitudeMicrodegrees: 80278470,
      elevationMeters: 14,
      timeZone: 'Asia/Kolkata',
    );
    const vakya = VakyaCivilContext(timeZone: 'Asia/Kolkata');
    const date = {'year': 2026, 'month': 4, 'day': 14};
    expect(
      tamil.formatTamilDate(
        date,
        thirukanitham,
        script: 'tamil',
        digits: 'tamil',
      ),
      '\u0b9a\u0bc6\u0bb5\u0bcd\u0bb5\u0bbe\u0baf\u0bcd, \u0be7 \u0b9a\u0bbf\u0ba4\u0bcd\u0ba4\u0bbf\u0bb0\u0bc8 \u0be8\u0be6\u0be8\u0bec',
    );
    final display = tamil.calendarDisplayInfo(date, thirukanitham);
    expect((display['tamil_date'] as Map)['display_month_name'],
        '\u0b9a\u0bbf\u0ba4\u0bcd\u0ba4\u0bbf\u0bb0\u0bc8');
    expect((display['year_cycle'] as Map)['display_name'],
        '\u0baa\u0bb0\u0bbe\u0baa\u0bb5');
    // Pongal 2026: the Vakya Thai 1 falls a day later.
    final comparison = tamil.compareCalendarProfiles(
      date: const {'year': 2026, 'month': 1, 'day': 14},
      thirukanithamContext: thirukanitham,
      vakyaContext: vakya,
    );
    expect(comparison['accuracy_assessment'], 'not_assessed');
    expect(comparison['differing_fields'], [
      'solar_date.month',
      'solar_date.day',
    ]);
    final beforeThai1 = tamil.thiruvalluvarYearInfo(
      const {'year': 2025, 'month': 1, 'day': 13},
      thirukanitham,
    );
    final onThai1 = tamil.thiruvalluvarYearInfo(
      const {'year': 2025, 'month': 1, 'day': 14},
      thirukanitham,
    );
    final afterThai1 = tamil.thiruvalluvarYearInfo(
      const {'year': 2025, 'month': 1, 'day': 15},
      thirukanitham,
    );
    expect(beforeThai1['thiruvalluvar_year'], 2055);
    expect(onThai1['thiruvalluvar_year'], 2056);
    expect(afterThai1['thiruvalluvar_year'], 2056);
    final officialConflict = tamil.thiruvalluvarYearInfo(
      const {'year': 2026, 'month': 1, 'day': 14},
      thirukanitham,
    );
    expect(officialConflict['official_equivalence'], 'not_established');
    expect(officialConflict['thiruvalluvar_year'], 2057);
  });
  test('Thirukanitham primary lunar phases match USNO UTC minutes', () {
    final result = tamil.lunarPhaseEvents(
      startUnixSeconds: 1736121600,
      endUnixSeconds: 1738195200,
    );
    expect(result.events.map((event) => event.phase), [
      'first_quarter',
      'full_moon',
      'last_quarter',
      'new_moon',
    ]);
    expect(result.events.map((event) => event.utcMinute), [
      {'year': 2025, 'month': 1, 'day': 6, 'hour': 23, 'minute': 56},
      {'year': 2025, 'month': 1, 'day': 13, 'hour': 22, 'minute': 27},
      {'year': 2025, 'month': 1, 'day': 21, 'hour': 20, 'minute': 31},
      {'year': 2025, 'month': 1, 'day': 29, 'hour': 12, 'minute': 36},
    ]);
  });
  test('lexicon pack manifest and convenience APIs', () {
    final absentInput = _absentGoldenInput(golden);
    final envSha = Platform.environment['TAMIL_LEXICON_MANIFEST_SHA256'];
    final envVer = Platform.environment['TAMIL_LEXICON_DATASET_VERSION'];
    final rawPackManifests =
        Platform.environment['TAMIL_LEXICON_PACK_MANIFESTS'];
    final envPackManifests =
        rawPackManifests == null || rawPackManifests.isEmpty
            ? null
            : jsonDecode(rawPackManifests) as Map<String, dynamic>;

    final packs = tamil.lexiconPacks();
    if (profile == 'default') {
      expect(packs, isEmpty);
      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf'),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: pack unavailable 'core'",
        )),
      );
      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf', packs: []),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          'lexicon: packs must be a nonempty string array',
        )),
      );
      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf',
            packs: ['unknown']),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: unknown pack 'unknown'",
        )),
      );
    } else if (profile == 'core') {
      expect(packs, hasLength(1));
      final core = packs.first;
      _assertPackMatchesManifest(core, _readPackManifest(root, 'core'));
      if (envSha != null && envSha.isNotEmpty) {
        expect(core['manifest_sha256'], envSha);
      }
      if (envVer != null && envVer.isNotEmpty) {
        expect(core['dataset_version'], envVer);
      }

      final matched = tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf');
      expect(matched['status'], 'matched');
      expect(matched['entries'] as List, hasLength(2));
      expect(
          tamil.lexiconLookup('\u0b85\u0b9f\u0b9f\u0bbe',
              packs: ['core'])['status'],
          'matched');
      final missing = tamil.lexiconLookup(absentInput);
      expect(missing['status'], 'not_found');
      expect(missing['entries'], isEmpty);

      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf',
            packs: ['regional']),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: pack unavailable 'regional'",
        )),
      );
      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf',
            region: 'LK-JAFFNA'),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: unknown region 'LK-JAFFNA'",
        )),
      );
      expect(
        () => tamil.lexiconLookup('\u0b85\u0bb1\u0bbf\u0b95\u0bcd\u0b95\u0bc8',
            register: 'written'),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: unknown register 'written'",
        )),
      );
    } else if (profile == 'full') {
      const expectedIds = ['core', 'names_taxa', 'regional'];
      expect(packs.map((pack) => pack['id']).toList(), expectedIds);
      for (var i = 0; i < expectedIds.length; i++) {
        final packId = expectedIds[i];
        final pack = packs[i];
        _assertPackMatchesManifest(pack, _readPackManifest(root, packId));
        if (envPackManifests != null) {
          final expected = envPackManifests[packId] as Map<String, dynamic>;
          expect(pack['dataset_version'], expected['dataset_version']);
          expect(pack['manifest_sha256'], expected['manifest_sha256']);
        }
      }
      final core = packs.first;
      if (envSha != null && envSha.isNotEmpty) {
        expect(core['manifest_sha256'], envSha);
      }
      if (envVer != null && envVer.isNotEmpty) {
        expect(core['dataset_version'], envVer);
      }

      final matched = tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf');
      expect(matched['status'], 'matched');
      expect(matched['entries'] as List, hasLength(2));
      expect(matched['packs'], [core]);
      final allPacks = tamil.lexiconLookup(
        '\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf',
        packs: ['core', 'names_taxa', 'regional'],
      );
      expect(allPacks['status'], 'matched');
      expect(allPacks['packs'], packs);
      for (final packId in ['names_taxa', 'regional']) {
        final sample = _firstCanonicalWrittenForm(root, packId);
        final packMatch = tamil.lexiconLookup(sample, packs: [packId]);
        expect(packMatch['status'], 'matched');
        expect(packMatch['entries'] as List, isNotEmpty);
      }
      final missing = tamil.lexiconLookup(absentInput);
      expect(missing['status'], 'not_found');
      expect(missing['entries'], isEmpty);

      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf',
            packs: ['terminology']),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: pack unavailable 'terminology'",
        )),
      );
      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf', packs: []),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          'lexicon: packs must be a nonempty string array',
        )),
      );
      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf',
            packs: ['unknown']),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: unknown pack 'unknown'",
        )),
      );
      expect(
        () => tamil.lexiconLookup('\u0ba8\u0ba9\u0bcd\u0bb1\u0bbf',
            region: 'LK-JAFFNA'),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: unknown region 'LK-JAFFNA'",
        )),
      );
      expect(
        () => tamil.lexiconLookup('\u0b85\u0bb1\u0bbf\u0b95\u0bcd\u0b95\u0bc8',
            register: 'written'),
        throwsA(isA<ArgumentError>().having(
          (error) => error.message,
          'message',
          "lexicon: unknown register 'written'",
        )),
      );
    } else {
      throw StateError('Unsupported TAMIL_LEXICON_PROFILE=$profile');
    }
  });

  test('punarchi convenience APIs', () {
    expect(
      tamil.punarchiJoin(
        'மரம்',
        'ஐ',
        context: {'relation': 'vetrumai', 'subtype': 'case_2'},
      )['surface'],
      'மரத்தை',
    );
    final candidates = tamil.punarchiSplitCandidates('கல்லடி');
    expect(
      candidates.any((c) =>
          c['first'] == 'கல்' &&
          c['second'] == 'அடி' &&
          c['sutra'] == 205 &&
          c['split_byte'] == 9 &&
          c['split_unit'] == 2),
      isTrue,
    );
    expect(tamil.punarchiRules().length, 117);
  });
}

String _packDirPath(String root, String packId) {
  switch (packId) {
    case 'core':
      return '$root/lexicon/dictionary';
    case 'names_taxa':
      return '$root/lexicon/packs/names_taxa';
    case 'regional':
      return '$root/lexicon/packs/regional';
    default:
      throw StateError('Unsupported packId $packId');
  }
}

Map<String, dynamic> _readPackManifest(String root, String packId) {
  final packsToml =
      File('${_packDirPath(root, packId)}/packs.toml').readAsStringSync();
  String strField(String key) =>
      RegExp('^$key\\s*=\\s*"([^"]+)"', multiLine: true)
          .firstMatch(packsToml)!
          .group(1)!;
  int intField(String key) =>
      int.parse(RegExp('^$key\\s*=\\s*(\\d+)', multiLine: true)
          .firstMatch(packsToml)!
          .group(1)!);
  return {
    'pack_id': strField('pack_id'),
    'dataset_version': strField('dataset_version'),
    'schema_version': intField('schema_version'),
    'index_format_version': intField('index_format_version'),
    'manifest_sha256': strField('manifest_sha256'),
    'unknown_region_entries': intField('unknown_region_entries'),
  };
}

List<List<String>> _parseCsvRows(String raw) {
  final rows = <List<String>>[];
  var row = <String>[];
  final cell = StringBuffer();
  var inQuotes = false;
  for (var i = 0; i < raw.length; i++) {
    final ch = raw[i];
    if (inQuotes) {
      if (ch == '"') {
        if (i + 1 < raw.length && raw[i + 1] == '"') {
          cell.write('"');
          i++;
        } else {
          inQuotes = false;
        }
      } else {
        cell.write(ch);
      }
    } else if (ch == '"') {
      inQuotes = true;
    } else if (ch == ',') {
      row.add(cell.toString());
      cell.clear();
    } else if (ch == '\n') {
      row.add(cell.toString());
      if (row.length > 1 || row.first.isNotEmpty) rows.add(row);
      row = <String>[];
      cell.clear();
    } else if (ch != '\r') {
      cell.write(ch);
    }
  }
  if (cell.isNotEmpty || row.isNotEmpty) {
    row.add(cell.toString());
    rows.add(row);
  }
  return rows;
}

String _firstCanonicalWrittenForm(String root, String packId) {
  final csvPath = '${_packDirPath(root, packId)}/assertions.csv';
  final rows = _parseCsvRows(File(csvPath).readAsStringSync());
  final headers = rows.first;
  final subjectKindIdx = headers.indexOf('subject_kind');
  final valueJsonIdx = headers.indexOf('value_json');
  for (var i = 1; i < rows.length; i++) {
    final cols = rows[i];
    if (cols[subjectKindIdx] == 'form') {
      final parsed = jsonDecode(cols[valueJsonIdx]);
      if (parsed is String && parsed.isNotEmpty) return parsed;
    }
  }
  throw StateError('No canonical form assertion found in $csvPath');
}

String _absentGoldenInput(String golden) {
  final lines = File('$golden/lexicon_lookup.jsonl').readAsLinesSync();
  for (final line in lines) {
    final row = jsonDecode(line) as Map<String, dynamic>;
    if (row['id'] == 'lexicon_lookup_not_found_absent_007') {
      expect((row['expected'] as Map)['status'], 'not_found');
      return row['input'] as String;
    }
  }
  throw StateError('Missing lexicon_lookup_not_found_absent_007 golden vector');
}

void _assertPackMatchesManifest(
    Map<String, dynamic> pack, Map<String, dynamic> manifest) {
  expect(pack['id'], manifest['pack_id']);
  expect(pack['dataset_version'], manifest['dataset_version']);
  expect(pack['schema_version'], manifest['schema_version']);
  expect(pack['index_format_version'], manifest['index_format_version']);
  expect(pack['manifest_sha256'], manifest['manifest_sha256']);
  expect(pack['available'], isTrue);
  expect((pack['coverage'] as Map)['unknown_region_entries'],
      manifest['unknown_region_entries']);
}

Map<String, dynamic> vectorRequest(Map<String, dynamic> row) {
  if (!['lexicon_lookup', 'lexicon_packs'].contains(row['op'])) return row;
  final request = Map<String, dynamic>.from(row);
  for (final key in [
    'id',
    'expected',
    'expected_error',
    'dialect',
    'tags',
    'source',
    'unicode_exceptions'
  ]) {
    request.remove(key);
  }
  return request;
}
