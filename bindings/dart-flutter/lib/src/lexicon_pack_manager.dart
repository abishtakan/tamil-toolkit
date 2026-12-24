import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

import '../tamil_toolkit.dart';

class LexiconDownloadResult {
  final String directory;
  final List<String> downloaded;
  final List<String> skipped;
  final String manifestUrl;

  const LexiconDownloadResult({
    required this.directory,
    required this.downloaded,
    required this.skipped,
    required this.manifestUrl,
  });
}

class TamilLexiconPackManager {
  /// Pinned, because `releases/latest` moves to releases that carry no packs.
  static const String defaultManifestUrl =
      'https://github.com/abishtakan/tamil-toolkit/releases/download/lexicon-packs-0.3.0/MANIFEST.json';

  /// The published manifest is about 30 KB.
  static const int _maxManifestBytes = 1024 * 1024;

  static const Set<String> _openLitePackIds = {
    'core',
    'names_taxa',
    'regional',
  };

  final TamilToolkit? toolkit;

  const TamilLexiconPackManager([this.toolkit]);

  static String resolveDefaultDirectory() {
    final envDir = Platform.environment['TAMIL_LEXICON_DIR']?.trim();
    if (envDir != null && envDir.isNotEmpty) {
      return envDir;
    }
    final home = Platform.environment['HOME'] ??
        Platform.environment['USERPROFILE'] ??
        '.';
    return '$home${Platform.pathSeparator}.tamil-toolkit${Platform.pathSeparator}lexicon-packs';
  }

  static String resolveDefaultManifestUrl() {
    final envUrl = Platform.environment['TAMIL_LEXICON_MANIFEST_URL']?.trim();
    if (envUrl != null && envUrl.isNotEmpty) {
      return envUrl;
    }
    return defaultManifestUrl;
  }

  static List<Map<String, dynamic>> filterManifestPacks(
    Map<String, dynamic> manifest, {
    String profile = 'open',
    List<String>? packs,
  }) {
    final rawPacks = manifest['packs'];
    if (rawPacks is! List) {
      throw const FormatException("lexicon: manifest missing 'packs' list");
    }
    final entries =
        rawPacks.map((e) => Map<String, dynamic>.from(e as Map)).toList();

    if (packs != null) {
      final byId = <String, Map<String, dynamic>>{};
      for (final entry in entries) {
        final summary = entry['summary'];
        if (summary is Map && summary['pack_id'] is String) {
          byId[summary['pack_id'] as String] = entry;
        }
      }
      final selected = <Map<String, dynamic>>[];
      final seen = <String>{};
      for (final packId in packs) {
        if (!seen.add(packId)) continue;
        final found = byId[packId];
        if (found == null) {
          throw ArgumentError("lexicon: unknown pack '$packId'");
        }
        selected.add(found);
      }
      return selected;
    }

    final norm = profile.trim().toLowerCase().replaceAll('_', '-');
    if (norm == 'open-lite' || norm == 'lite') {
      return entries
          .where((e) => _openLitePackIds.contains((e['summary'] as Map)['pack_id']))
          .toList();
    }
    if (norm == 'open' || norm == 'verified' || norm == 'verified-open') {
      return entries
          .where((e) => (e['summary'] as Map)['pack_tier'] == 'verified_open')
          .toList();
    }
    if (norm == 'local' || norm == 'local-historical') {
      return entries
          .where((e) => (e['summary'] as Map)['pack_tier'] == 'local_historical')
          .toList();
    }
    if (norm == 'full' || norm == 'all') {
      return entries;
    }
    throw ArgumentError("lexicon: unknown profile '$profile'");
  }

  Future<LexiconDownloadResult> downloadProfile({
    String profile = 'open',
    List<String>? packs,
    String? directory,
    String? manifestUrl,
    bool force = false,
  }) async {
    final destDir = Directory(directory ?? resolveDefaultDirectory());
    final resolvedManifestUrl = manifestUrl ?? resolveDefaultManifestUrl();
    final manifestUri = Uri.parse(resolvedManifestUrl);

    final client = HttpClient();
    final staged = <(File, File)>[];
    try {
      final manifestBytes = await _fetchBytes(
          client, manifestUri, manifestUri, _maxManifestBytes);
      final manifest =
          jsonDecode(utf8.decode(manifestBytes)) as Map<String, dynamic>;
      final selected =
          filterManifestPacks(manifest, profile: profile, packs: packs);

      await destDir.create(recursive: true);

      final downloaded = <String>[];
      final skipped = <String>[];

      for (final entry in selected) {
        final summary = Map<String, dynamic>.from(entry['summary'] as Map);
        final packId = summary['pack_id'] as String;
        final expectedSha =
            (summary['checksum_sha256'] as String).toLowerCase();
        final expectedFileSha = (entry['file_sha256'] as String?)?.toLowerCase();
        if (expectedSha.isEmpty) {
          throw StateError(
              "lexicon: manifest entry '$packId' missing checksum_sha256");
        }

        final byteLen = summary['byte_len'];
        if (byteLen is! int || byteLen <= 0) {
          throw StateError("lexicon: manifest entry '$packId' missing byte_len");
        }

        final relPath = _validateRelativePath(entry['file'] as String);
        final targetFile = File(_joinPath(destDir.path, relPath));
        await targetFile.parent.create(recursive: true);

        if (!force && await targetFile.exists()) {
          final existingBytes = await targetFile.readAsBytes();
          if (_matchesPack(existingBytes, expectedSha, expectedFileSha)) {
            skipped.add(packId);
            continue;
          }
        }

        final explicitUrl = entry['url'] as String?;
        Future<Uint8List> fetch(Uri uri) =>
            _fetchBytes(client, uri, manifestUri, byteLen);
        Uint8List bytes;
        if (explicitUrl != null && explicitUrl.isNotEmpty) {
          bytes = await fetch(Uri.parse(explicitUrl));
        } else {
          try {
            bytes = await fetch(manifestUri.resolve(relPath));
          } on IOException {
            // GitHub release assets are flat, whatever folder the manifest names.
            bytes = await fetch(manifestUri.resolve(relPath.split('/').last));
          }
        }
        if (!_matchesPack(bytes, expectedSha, expectedFileSha)) {
          throw StateError(
              "lexicon: SHA-256 mismatch for '$packId': expected pack checksum $expectedSha");
        }
        staged.add((await _stageFile(targetFile, bytes), targetFile));
        downloaded.add(packId);
      }

      final manifestTarget =
          File('${destDir.path}${Platform.pathSeparator}MANIFEST.json');
      staged.add((await _stageFile(manifestTarget, manifestBytes), manifestTarget));
      for (final (temporary, target) in staged) {
        await _replaceFile(temporary, target);
      }

      return LexiconDownloadResult(
        directory: destDir.path,
        downloaded: downloaded,
        skipped: skipped,
        manifestUrl: resolvedManifestUrl,
      );
    } finally {
      client.close(force: true);
      for (final (temporary, _) in staged) {
        await _removeStagingFile(temporary);
      }
    }
  }

  Map<String, dynamic> loadFromDirectory(
    String dir, {
    String profile = 'full',
    bool replace = true,
  }) {
    final tk = _requireToolkit();
    return tk.lexiconInit(profile: profile, path: dir, replace: replace);
  }

  Map<String, dynamic> loadPackBytes(String packId, Uint8List bytes) {
    final tk = _requireToolkit();
    final summary = tk.lexiconLoadPackBytes(bytes);
    if (packId.isNotEmpty && summary['pack_id'] != packId) {
      throw StateError(
          "lexicon: loaded pack_id '${summary['pack_id']}' did not match expected '$packId'");
    }
    return summary;
  }

  TamilToolkit _requireToolkit() {
    final tk = toolkit;
    if (tk == null) {
      throw StateError(
          'TamilLexiconPackManager requires a TamilToolkit instance to mount packs');
    }
    return tk;
  }

  static Future<File> _stageFile(File target, List<int> bytes) async {
    final staging = await target.parent.createTemp('.tamil-pack-');
    final temporary = File('${staging.path}${Platform.pathSeparator}download');
    try {
      await temporary.writeAsBytes(bytes, flush: true);
      return temporary;
    } catch (_) {
      await _removeStagingFile(temporary);
      rethrow;
    }
  }

  /// Windows refuses to replace a file while another download is replacing it.
  static Future<void> _replaceFile(File temporary, File target) async {
    for (var retries = 10;; retries--) {
      try {
        await temporary.rename(target.path);
        return;
      } on PathAccessException {
        if (!Platform.isWindows || retries == 0) rethrow;
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }
    }
  }

  static Future<void> _removeStagingFile(File temporary) async {
    if (await temporary.exists()) await temporary.delete();
    await temporary.parent.delete();
  }

  /// Read at most [limit] bytes from [uri].
  ///
  /// A manifest may not send the client to local files or downgrade it from
  /// HTTPS, either directly or through a redirect.
  static Future<Uint8List> _fetchBytes(
      HttpClient client, Uri uri, Uri manifestUri, int limit) async {
    final allowed = switch (manifestUri.scheme) {
      'https' => const ['https'],
      'http' => const ['http', 'https'],
      _ => const ['http', 'https', 'file'],
    };
    void checkScheme(Uri address) {
      if (!allowed.contains(address.scheme)) {
        throw UnsupportedError(
            "lexicon: unsupported URL scheme '${address.scheme}' in '$address'");
      }
    }

    checkScheme(uri);
    final Stream<List<int>> body;
    if (uri.scheme == 'file') {
      body = File.fromUri(uri).openRead();
    } else {
      final request = await client.getUrl(uri);
      request.headers.set(HttpHeaders.userAgentHeader, 'tamil-toolkit-dart');
      final response = await request.close();
      var location = uri;
      for (final redirect in response.redirects) {
        location = location.resolveUri(redirect.location);
        checkScheme(location);
      }
      if (response.statusCode < 200 || response.statusCode >= 300) {
        throw HttpException(
          'lexicon: HTTP ${response.statusCode} fetching $uri',
          uri: uri,
        );
      }
      body = response;
    }
    final builder = BytesBuilder(copy: false);
    await for (final chunk in body) {
      builder.add(chunk);
      if (builder.length > limit) {
        throw StateError("lexicon: '$uri' exceeds the expected size of $limit bytes");
      }
    }
    return builder.takeBytes();
  }

  static String _validateRelativePath(String rawPath) {
    final segments = rawPath.replaceAll('\\', '/').split('/');
    // On Windows a colon names a drive or an alternate data stream.
    if (segments.any((s) => s.isEmpty || s == '.' || s == '..' || s.contains(':')) ||
        !segments.last.endsWith('.tlpack')) {
      throw ArgumentError("lexicon: invalid manifest pack file path '$rawPath'");
    }
    return segments.join('/');
  }

  static String _joinPath(String baseDir, String posixRelPath) {
    final parts = posixRelPath.split('/');
    return [baseDir, ...parts].join(Platform.pathSeparator);
  }

  static bool _matchesPack(Uint8List bytes, String expected, String? fileSha) {
    if (String.fromCharCodes(bytes.take(8)) == 'TMLPACK2') {
      if (bytes.length < 224) return false;
      final stored = bytes.sublist(192, 224)
          .map((byte) => byte.toRadixString(16).padLeft(2, '0')).join();
      if (stored != expected) return false;
      final payload = Uint8List(bytes.length - 32)
        ..setRange(0, 192, bytes)
        ..setRange(192, bytes.length - 32, bytes, 224);
      if (sha256Hex(payload) != expected) return false;
    } else if (sha256Hex(bytes) != expected) {
      return false;
    }
    return fileSha == null || fileSha.isEmpty || sha256Hex(bytes) == fileSha;
  }

  static String sha256Hex(List<int> data) => _Sha256.digestHex(data);
}

class _Sha256 {
  static final Uint32List _iv = _computeRootWords(8, 2);
  static final Uint32List _rc = _computeRootWords(64, 3);

  static Uint32List _computeRootWords(int count, int rootOrder) {
    final out = Uint32List(count);
    var n = 2;
    var found = 0;
    while (found < count) {
      if (_isPrime(n)) {
        final root = rootOrder == 2
            ? math.sqrt(n)
            : math.pow(n.toDouble(), 1.0 / 3.0).toDouble();
        final frac = root - root.floorToDouble();
        out[found++] = (frac * 4294967296.0).floor() & 0xffffffff;
      }
      n++;
    }
    return out;
  }

  static bool _isPrime(int n) {
    if (n < 2) return false;
    for (var d = 2; d * d <= n; d++) {
      if (n % d == 0) return false;
    }
    return true;
  }

  static int _rotr(int x, int n) =>
      ((x >>> n) | (x << (32 - n))) & 0xffffffff;

  static String digestHex(List<int> input) {
    final len = input.length;
    final bitLen = len * 8;
    final padLen = ((len + 9 + 63) ~/ 64) * 64;
    final padded = Uint8List(padLen);
    padded.setRange(0, len, input);
    padded[len] = 0x80;
    final bd = ByteData.sublistView(padded);
    bd.setUint32(padLen - 8, (bitLen ~/ 0x100000000) & 0xffffffff, Endian.big);
    bd.setUint32(padLen - 4, bitLen & 0xffffffff, Endian.big);

    final h = Uint32List.fromList(_iv);
    final w = Uint32List(64);

    for (var offset = 0; offset < padLen; offset += 64) {
      for (var i = 0; i < 16; i++) {
        w[i] = bd.getUint32(offset + i * 4, Endian.big);
      }
      for (var i = 16; i < 64; i++) {
        final s0 = _rotr(w[i - 15], 7) ^ _rotr(w[i - 15], 18) ^ (w[i - 15] >>> 3);
        final s1 = _rotr(w[i - 2], 17) ^ _rotr(w[i - 2], 19) ^ (w[i - 2] >>> 10);
        w[i] = (w[i - 16] + s0 + w[i - 7] + s1) & 0xffffffff;
      }

      var a = h[0];
      var b = h[1];
      var c = h[2];
      var d = h[3];
      var e = h[4];
      var f = h[5];
      var g = h[6];
      var hh = h[7];

      for (var i = 0; i < 64; i++) {
        final s1 = _rotr(e, 6) ^ _rotr(e, 11) ^ _rotr(e, 25);
        final ch = (e & f) ^ ((~e) & g);
        final temp1 = (hh + s1 + ch + _rc[i] + w[i]) & 0xffffffff;
        final s0 = _rotr(a, 2) ^ _rotr(a, 13) ^ _rotr(a, 22);
        final maj = (a & b) ^ (a & c) ^ (b & c);
        final temp2 = (s0 + maj) & 0xffffffff;

        hh = g;
        g = f;
        f = e;
        e = (d + temp1) & 0xffffffff;
        d = c;
        c = b;
        b = a;
        a = (temp1 + temp2) & 0xffffffff;
      }

      h[0] = (h[0] + a) & 0xffffffff;
      h[1] = (h[1] + b) & 0xffffffff;
      h[2] = (h[2] + c) & 0xffffffff;
      h[3] = (h[3] + d) & 0xffffffff;
      h[4] = (h[4] + e) & 0xffffffff;
      h[5] = (h[5] + f) & 0xffffffff;
      h[6] = (h[6] + g) & 0xffffffff;
      h[7] = (h[7] + hh) & 0xffffffff;
    }

    final sb = StringBuffer();
    for (final word in h) {
      sb.write(word.toRadixString(16).padLeft(8, '0'));
    }
    return sb.toString();
  }
}
