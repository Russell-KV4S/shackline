import 'dart:ui' show AppExitResponse;

import 'package:material_ui/material_ui.dart';

import 'backend.dart';
import 'login_page.dart';
import 'radio_page.dart';
import 'session.dart';
import 'theme.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  Session? session;
  String? failure;
  try {
    session = Session(NativeBackend());
  } catch (e) {
    failure = '$e';
  }
  runApp(ShacklineApp(session: session, failure: failure));
}

class ShacklineApp extends StatefulWidget {
  const ShacklineApp({super.key, required this.session, this.failure});

  /// Absent if the engine could not be loaded.
  final Session? session;
  final String? failure;

  @override
  State<ShacklineApp> createState() => _ShacklineAppState();
}

class _ShacklineAppState extends State<ShacklineApp> {
  late final AppLifecycleListener _life;

  @override
  void initState() {
    super.initState();
    widget.session?.connectSaved();
    _life = AppLifecycleListener(
      // Never leave the microphone open because a key-up went to another window.
      onInactive: () => widget.session?.release(),
      onHide: () => widget.session?.release(),
      onPause: () => widget.session?.release(),
      onExitRequested: () async {
        widget.session?.shutDown();
        return AppExitResponse.exit;
      },
    );
  }

  @override
  void dispose() {
    _life.dispose();
    widget.session?.shutDown();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    if (session == null) return _app(systemTheme);
    return ValueListenableBuilder(valueListenable: session.theme, builder: (context, theme, _) => _app(theme));
  }

  /// Following the system, Material picks between the two as the computer changes.
  Widget _app(String theme) {
    final session = widget.session;
    final chosen = palettes[theme]?.$2;
    return MaterialApp(
      title: 'Shackline',
      debugShowCheckedModeBanner: false,
      theme: consoleTheme(chosen ?? lightPalette),
      darkTheme: consoleTheme(chosen ?? darkPalette),
      home: session == null
          ? Scaffold(
              body: Padding(
                padding: const EdgeInsets.all(24),
                child: SelectableText('The Shackline engine could not be loaded.\n\n${widget.failure}'),
              ),
            )
          : ListenableBuilder(
              listenable: session,
              builder: (context, _) => session.open ? RadioPage(session) : LoginPage(session, key: ValueKey(session.restores)),
            ),
    );
  }
}

/// Talkgroup numbers typed as a list; null if any of it is not one.
List<int>? parseGroups(String text) {
  final groups = <int>[];
  for (final word in text.split(RegExp(r'[\s,;]+'))) {
    if (word.isEmpty) continue;
    final number = int.tryParse(word);
    if (number == null || number < 1 || number > 0xffffff) return null;
    groups.add(number);
  }
  return groups;
}
