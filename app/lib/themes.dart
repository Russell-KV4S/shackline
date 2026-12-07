/// The colour themes. Each is a [Palette]; "system" follows the computer's own
/// light or dark setting with Shackline's two.
library;

import 'package:material_ui/material_ui.dart';

/// Every colour the screens use, by what it is for.
class Palette extends ThemeExtension<Palette> {
  const Palette({
    required this.brightness,
    required this.page,
    required this.side,
    required this.rule,
    required this.edge,
    required this.text,
    required this.soft,
    required this.bar,
    required this.onBar,
    required this.barSoft,
    required this.strong,
    required this.onStrong,
    required this.accent,
    required this.accentWash,
    required this.red,
    required this.redWash,
    required this.amber,
    required this.amberWash,
  });

  final Brightness brightness;

  /// The background, and what is written on a filled [accent], [red], [amber] or [soft].
  final Color page;
  final Color side;

  /// Faint dividing lines, and the fill of what cannot be pressed.
  final Color rule;

  /// Lines that must be seen: around buttons and boxes.
  final Color edge;
  final Color text;
  final Color soft;

  /// The bar across the top, dark in every theme.
  final Color bar;
  final Color onBar;
  final Color barSoft;

  /// The main buttons, the talk button among them.
  final Color strong;
  final Color onStrong;

  /// What is chosen, received or a link.
  final Color accent;
  final Color accentWash;

  /// On the air, and failures.
  final Color red;
  final Color redWash;

  /// Waiting and warnings.
  final Color amber;
  final Color amberWash;

  @override
  Palette copyWith() => this;

  @override
  Palette lerp(Palette? other, double t) {
    if (other == null) return this;
    Color mix(Color a, Color b) => Color.lerp(a, b, t)!;
    return Palette(
      brightness: t < 0.5 ? brightness : other.brightness,
      page: mix(page, other.page),
      side: mix(side, other.side),
      rule: mix(rule, other.rule),
      edge: mix(edge, other.edge),
      text: mix(text, other.text),
      soft: mix(soft, other.soft),
      bar: mix(bar, other.bar),
      onBar: mix(onBar, other.onBar),
      barSoft: mix(barSoft, other.barSoft),
      strong: mix(strong, other.strong),
      onStrong: mix(onStrong, other.onStrong),
      accent: mix(accent, other.accent),
      accentWash: mix(accentWash, other.accentWash),
      red: mix(red, other.red),
      redWash: mix(redWash, other.redWash),
      amber: mix(amber, other.amber),
      amberWash: mix(amberWash, other.amberWash),
    );
  }
}

const lightPalette = Palette(
  brightness: Brightness.light,
  page: Color(0xffffffff),
  side: Color(0xffeef1f4),
  rule: Color(0xffd9e0e6),
  edge: Color(0xff8797a6),
  text: Color(0xff17212b),
  soft: Color(0xff47586a),
  bar: Color(0xff17212b),
  onBar: Color(0xffffffff),
  barSoft: Color(0xffc3ced9),
  strong: Color(0xff17212b),
  onStrong: Color(0xffffffff),
  accent: Color(0xff1b5796),
  accentWash: Color(0xffe3eefa),
  red: Color(0xffb3331f),
  redWash: Color(0xfffbe7e3),
  amber: Color(0xff8a5300),
  amberWash: Color(0xfffff0d1),
);

const darkPalette = Palette(
  brightness: Brightness.dark,
  page: Color(0xff121820),
  side: Color(0xff19212b),
  rule: Color(0xff2b3643),
  edge: Color(0xff62748a),
  text: Color(0xffe4ebf2),
  soft: Color(0xffa9b8c8),
  bar: Color(0xff090e14),
  onBar: Color(0xffffffff),
  barSoft: Color(0xffc3ced9),
  strong: Color(0xff2d6cae),
  onStrong: Color(0xffffffff),
  accent: Color(0xff7ab7f0),
  accentWash: Color(0xff17304a),
  red: Color(0xffff8f7d),
  redWash: Color(0xff3f1d19),
  amber: Color(0xfff2bd57),
  amberWash: Color(0xff3a2c0e),
);

// The rest are well known editor themes, with some shades moved where the
// originals are too faint to read comfortably.

const _solarizedLight = Palette(
  brightness: Brightness.light,
  page: Color(0xfffdf6e3),
  side: Color(0xffeee8d5),
  rule: Color(0xffddd6c1),
  edge: Color(0xff93a1a1),
  text: Color(0xff073642),
  soft: Color(0xff4b6169),
  bar: Color(0xff073642),
  onBar: Color(0xfffdf6e3),
  barSoft: Color(0xffa7b6b6),
  strong: Color(0xff073642),
  onStrong: Color(0xfffdf6e3),
  accent: Color(0xff1b6697),
  accentWash: Color(0xffe2ecea),
  red: Color(0xffb92523),
  redWash: Color(0xfff9e3d3),
  amber: Color(0xff7a5c00),
  amberWash: Color(0xfff7ebbd),
);

const _solarizedDark = Palette(
  brightness: Brightness.dark,
  page: Color(0xff002b36),
  side: Color(0xff073642),
  rule: Color(0xff14505e),
  edge: Color(0xff586e75),
  text: Color(0xffeee8d5),
  soft: Color(0xffb5c4c4),
  bar: Color(0xff001f27),
  onBar: Color(0xfffdf6e3),
  barSoft: Color(0xffa7b6b6),
  strong: Color(0xff2aa198),
  onStrong: Color(0xff002b36),
  accent: Color(0xff55aee8),
  accentWash: Color(0xff0a4152),
  red: Color(0xffff8078),
  redWash: Color(0xff3d2a30),
  amber: Color(0xffd6a71a),
  amberWash: Color(0xff2f3a22),
);

const _dracula = Palette(
  brightness: Brightness.dark,
  page: Color(0xff282a36),
  side: Color(0xff21222c),
  rule: Color(0xff44475a),
  edge: Color(0xff6272a4),
  text: Color(0xfff8f8f2),
  soft: Color(0xffb6bdda),
  bar: Color(0xff191a21),
  onBar: Color(0xfff8f8f2),
  barSoft: Color(0xffb6bdda),
  strong: Color(0xffbd93f9),
  onStrong: Color(0xff21222c),
  accent: Color(0xff8be9fd),
  accentWash: Color(0xff2f4553),
  red: Color(0xffff9696),
  redWash: Color(0xff472b37),
  amber: Color(0xffffb86c),
  amberWash: Color(0xff46382f),
);

const _nord = Palette(
  brightness: Brightness.dark,
  page: Color(0xff2e3440),
  side: Color(0xff3b4252),
  rule: Color(0xff4c566a),
  edge: Color(0xff7b88a1),
  text: Color(0xffeceff4),
  soft: Color(0xffcbd3e1),
  bar: Color(0xff242933),
  onBar: Color(0xffeceff4),
  barSoft: Color(0xffc2cbdb),
  strong: Color(0xff88c0d0),
  onStrong: Color(0xff2e3440),
  accent: Color(0xff8fbcbb),
  accentWash: Color(0xff374755),
  red: Color(0xfff3b3b9),
  redWash: Color(0xff4b343e),
  amber: Color(0xffebcb8b),
  amberWash: Color(0xff494336),
);

const _gruvbox = Palette(
  brightness: Brightness.dark,
  page: Color(0xff282828),
  side: Color(0xff32302f),
  rule: Color(0xff504945),
  edge: Color(0xff7c6f64),
  text: Color(0xffebdbb2),
  soft: Color(0xffcec0a6),
  bar: Color(0xff1d2021),
  onBar: Color(0xfffbf1c7),
  barSoft: Color(0xffd5c4a1),
  strong: Color(0xffd79921),
  onStrong: Color(0xff1d2021),
  accent: Color(0xff8ebaa4),
  accentWash: Color(0xff33423d),
  red: Color(0xffff9282),
  redWash: Color(0xff472a27),
  amber: Color(0xfffabd2f),
  amberWash: Color(0xff453a22),
);

const _catppuccinLatte = Palette(
  brightness: Brightness.light,
  page: Color(0xffeff1f5),
  side: Color(0xffe6e9ef),
  rule: Color(0xffccd0da),
  edge: Color(0xff8c8fa1),
  text: Color(0xff4c4f69),
  soft: Color(0xff55586f),
  bar: Color(0xff1e1e2e),
  onBar: Color(0xffeff1f5),
  barSoft: Color(0xffbac2de),
  strong: Color(0xff8839ef),
  onStrong: Color(0xffffffff),
  accent: Color(0xff1a56d6),
  accentWash: Color(0xffdce3f8),
  red: Color(0xffb40e34),
  redWash: Color(0xfff6dde3),
  amber: Color(0xff855000),
  amberWash: Color(0xfff7e9cd),
);

const _catppuccinMocha = Palette(
  brightness: Brightness.dark,
  page: Color(0xff1e1e2e),
  side: Color(0xff181825),
  rule: Color(0xff313244),
  edge: Color(0xff6c7086),
  text: Color(0xffcdd6f4),
  soft: Color(0xffa6adc8),
  bar: Color(0xff11111b),
  onBar: Color(0xffcdd6f4),
  barSoft: Color(0xffa6adc8),
  strong: Color(0xffcba6f7),
  onStrong: Color(0xff1e1e2e),
  accent: Color(0xff89b4fa),
  accentWash: Color(0xff2b3552),
  red: Color(0xfff38ba8),
  redWash: Color(0xff43283a),
  amber: Color(0xfff9e2af),
  amberWash: Color(0xff423b34),
);

const _tokyoNight = Palette(
  brightness: Brightness.dark,
  page: Color(0xff1a1b26),
  side: Color(0xff16161e),
  rule: Color(0xff2f3549),
  edge: Color(0xff565f89),
  text: Color(0xffc0caf5),
  soft: Color(0xff9aa5ce),
  bar: Color(0xff101017),
  onBar: Color(0xffc0caf5),
  barSoft: Color(0xff9aa5ce),
  strong: Color(0xff7aa2f7),
  onStrong: Color(0xff1a1b26),
  accent: Color(0xff7dcfff),
  accentWash: Color(0xff1f3350),
  red: Color(0xfff7768e),
  redWash: Color(0xff3d2433),
  amber: Color(0xffe0af68),
  amberWash: Color(0xff3a3028),
);

/// Follows the computer, and is what is used until another is chosen.
const systemTheme = 'system';

/// The themes that can be chosen, by the name saved in the settings.
const palettes = <String, (String, Palette)>{
  'light': ('Light', lightPalette),
  'dark': ('Dark', darkPalette),
  'solarized-light': ('Solarized Light', _solarizedLight),
  'solarized-dark': ('Solarized Dark', _solarizedDark),
  'catppuccin-latte': ('Catppuccin Latte', _catppuccinLatte),
  'catppuccin-mocha': ('Catppuccin Mocha', _catppuccinMocha),
  'dracula': ('Dracula', _dracula),
  'nord': ('Nord', _nord),
  'gruvbox': ('Gruvbox', _gruvbox),
  'tokyo-night': ('Tokyo Night', _tokyoNight),
};
