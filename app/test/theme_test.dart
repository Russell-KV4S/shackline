// The colour themes: that they can be read, and how one is chosen.

import 'dart:math' show max, min;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:shackline/main.dart';
import 'package:shackline/session.dart';
import 'package:shackline/theme.dart';

import 'widget_test.dart' show FakeBackend, connected, tick;

/// How far apart two colours are, from 1 to 21, as the web accessibility rules count it.
double contrast(Color a, Color b) {
  final x = a.computeLuminance(), y = b.computeLuminance();
  return (max(x, y) + 0.05) / (min(x, y) + 0.05);
}

Palette shown(WidgetTester tester) => tester.element(find.byType(Scaffold).last).colours;

void main() {
  // As wide as the other screen tests, so that the menu is beside the rest.
  setUp(() => TestWidgetsFlutterBinding.ensureInitialized().platformDispatcher.views.first
    ..physicalSize = const Size(1100, 900)
    ..devicePixelRatio = 1);

  test('every theme can be read', () {
    final faint = <String>[];
    for (final MapEntry(value: (name, p)) in palettes.entries) {
      // Text, and what it is written on.
      final pairs = {
        'text on page': (p.text, p.page),
        'text on side': (p.text, p.side),
        'text on accent wash': (p.text, p.accentWash),
        'text on red wash': (p.text, p.redWash),
        'text on amber wash': (p.text, p.amberWash),
        'soft on page': (p.soft, p.page),
        'soft on side': (p.soft, p.side),
        'soft on accent wash': (p.soft, p.accentWash),
        'soft on red wash': (p.soft, p.redWash),
        'accent on page': (p.accent, p.page),
        'accent on side': (p.accent, p.side),
        'accent on accent wash': (p.accent, p.accentWash),
        'red on page': (p.red, p.page),
        'red on side': (p.red, p.side),
        'red on accent wash': (p.red, p.accentWash),
        'soft on rule': (p.soft, p.rule),
        'page on amber': (p.page, p.amber),
        'page on soft': (p.page, p.soft),
        'button': (p.onStrong, p.strong),
        'bar': (p.onBar, p.bar),
        'number on bar': (p.barSoft, p.bar),
      };
      for (final MapEntry(key: what, value: (a, b)) in pairs.entries) {
        if (contrast(a, b) < 4.5) faint.add('$name, $what: ${contrast(a, b).toStringAsFixed(2)}');
      }
      for (final lamp in [Brand.green, Brand.orange]) {
        if (contrast(lamp, p.bar) < 3) faint.add('$name, lamp on bar: ${contrast(lamp, p.bar).toStringAsFixed(2)}');
      }
      expect(ThemeData.estimateBrightnessForColor(p.page), p.brightness, reason: name);
    }
    expect(faint, isEmpty, reason: faint.join('\n'));
  });

  testWidgets('follows the computer until a theme is chosen', (tester) async {
    tester.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
    final session = Session(FakeBackend());
    await tester.pumpWidget(ShacklineApp(session: session));
    expect(shown(tester).page, lightPalette.page);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    await tester.pumpAndSettle();
    expect(shown(tester).page, darkPalette.page);
    session.shutDown();
  });

  testWidgets('a saved theme is used whatever the computer is set to', (tester) async {
    tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
    final backend = FakeBackend();
    backend.saved = {...backend.saved, 'theme': 'solarized-light'};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    expect(shown(tester).page, palettes['solarized-light']!.$2.page);
    session.shutDown();
  });

  testWidgets('a theme this version does not know follows the computer', (tester) async {
    tester.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
    final backend = FakeBackend();
    backend.saved = {...backend.saved, 'theme': 'from-a-later-one'};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    expect(shown(tester).page, lightPalette.page);
    session.shutDown();
  });

  testWidgets('a theme is picked in Settings, saved, and can be given up', (tester) async {
    tester.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
    final (backend, session) = await connected(tester);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle(tick);

    Future<void> pick(String theme) async {
      final tile = find.byKey(Key('theme-$theme'));
      await tester.ensureVisible(tile);
      await tester.pump(tick);
      await tester.tap(tile);
      await tester.pump(tick);
      await tester.pump(const Duration(seconds: 1));
    }

    await pick('dracula');
    expect(backend.preferred.last, {'theme': 'dracula'});
    // Still on the settings screen, now in the new colours.
    expect(find.text('Appearance'), findsOneWidget);
    expect(shown(tester).page, palettes['dracula']!.$2.page);

    await pick('system');
    expect(backend.preferred.last, {'theme': 'system'});
    expect(shown(tester).page, lightPalette.page);

    // Every one draws the screens without complaint.
    for (final theme in palettes.keys) {
      await pick(theme);
      expect(tester.takeException(), isNull, reason: theme);
    }
    session.shutDown();
  });
}
