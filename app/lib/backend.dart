/// The Rust engine, reached through its C interface. Text both ways is JSON.
library;

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';

typedef Json = Map<String, dynamic>;

/// What the screens need from the engine; tests provide their own.
abstract class Backend {
  Json load();
  Json start(Json request);
  Json command(Json request);
  Json poll();
  Json stop();
  Json forget();
  Json prefer(Json request);
  Json directory(Json request);
  Json recordings(Json request);
  Json voice(Json request);
  Json update(Json request);
  Json cast(Json request);
  Json backup(Json request);
}

typedef _Plain = Pointer<Utf8> Function();
typedef _Asking = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _FreeNative = Void Function(Pointer<Utf8>);
typedef _Free = void Function(Pointer<Utf8>);

class NativeBackend implements Backend {
  NativeBackend() : this._(DynamicLibrary.open(_name()));

  NativeBackend._(DynamicLibrary library)
      : _load = library.lookupFunction<_Plain, _Plain>('tx_load'),
        _start = library.lookupFunction<_Asking, _Asking>('tx_start'),
        _command = library.lookupFunction<_Asking, _Asking>('tx_command'),
        _poll = library.lookupFunction<_Plain, _Plain>('tx_poll'),
        _stop = library.lookupFunction<_Plain, _Plain>('tx_stop'),
        _forget = library.lookupFunction<_Plain, _Plain>('tx_forget'),
        _prefer = library.lookupFunction<_Asking, _Asking>('tx_prefer'),
        _directory = library.lookupFunction<_Asking, _Asking>('tx_directory'),
        _recordings = library.lookupFunction<_Asking, _Asking>('tx_recordings'),
        _voice = library.lookupFunction<_Asking, _Asking>('tx_voice'),
        _update = library.lookupFunction<_Asking, _Asking>('tx_update'),
        _cast = library.lookupFunction<_Asking, _Asking>('tx_cast'),
        _backup = library.lookupFunction<_Asking, _Asking>('tx_backup'),
        _release = library.lookupFunction<_FreeNative, _Free>('tx_free');

  final _Plain _load, _poll, _stop, _forget;
  final _Asking _start, _command, _prefer, _directory, _recordings, _voice, _update, _cast, _backup;
  final _Free _release;

  static String _name() {
    if (Platform.isWindows) return 'shackline_engine.dll';
    if (Platform.isMacOS) return 'libshackline_engine.dylib';
    return 'libshackline_engine.so';
  }

  Json _take(Pointer<Utf8> reply) {
    try {
      return jsonDecode(reply.toDartString()) as Json;
    } finally {
      _release(reply);
    }
  }

  Json _ask(_Asking function, Json request) {
    final text = jsonEncode(request).toNativeUtf8();
    try {
      return _take(function(text));
    } finally {
      malloc.free(text);
    }
  }

  @override
  Json load() => _take(_load());
  @override
  Json start(Json request) => _ask(_start, request);
  @override
  Json command(Json request) => _ask(_command, request);
  @override
  Json poll() => _take(_poll());
  @override
  Json stop() => _take(_stop());
  @override
  Json forget() => _take(_forget());
  @override
  Json prefer(Json request) => _ask(_prefer, request);
  @override
  Json directory(Json request) => _ask(_directory, request);
  @override
  Json recordings(Json request) => _ask(_recordings, request);
  @override
  Json voice(Json request) => _ask(_voice, request);
  @override
  Json update(Json request) => _ask(_update, request);
  @override
  Json cast(Json request) => _ask(_cast, request);
  @override
  Json backup(Json request) => _ask(_backup, request);
}
