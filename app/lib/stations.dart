/// How stations are named, and typing one in.
library;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'session.dart';
import 'theme.dart';

/// Whose a callsign is: name and number, and with [place] where they are.
String? identity(Person? p, {bool place = false}) =>
    p == null ? null : [if (p.name.isNotEmpty) p.name, '${p.id}', if (place && p.place.isNotEmpty) p.place].join(' · ');

/// Whether a station is on the network, as the server last said: a filled dot
/// for on, an empty one for not, and nothing where it is not known.
class PresenceMark extends StatelessWidget {
  const PresenceMark(this.on, {super.key});

  final bool? on;

  @override
  Widget build(BuildContext context) {
    final on = this.on;
    if (on == null) return const SizedBox(width: 10, height: 10);
    return Tooltip(
      message: on ? 'On now' : 'Not on now',
      child: Semantics(
        label: on ? 'On now' : 'Not on now',
        child: Container(
          width: 10,
          height: 10,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: on ? context.colours.accent : null,
            border: Border.all(color: on ? context.colours.accent : context.colours.soft, width: 1.5),
          ),
        ),
      ),
    );
  }
}

/// A box for a station, by number or by callsign. Underneath it says whose the
/// number is, or offers the stations the callsign might mean.
class StationField extends StatelessWidget {
  const StationField(this.session, this.controller, {super.key, required this.fieldKey, required this.label, this.onSubmitted});

  final Session session;
  final TextEditingController controller;
  final Key fieldKey;
  final String label;
  final VoidCallback? onSubmitted;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 4,
      children: [
        TextField(
          key: fieldKey,
          controller: controller,
          style: mono.copyWith(fontSize: 16),
          decoration: boxed(context, label),
          textCapitalization: TextCapitalization.characters,
          autocorrect: false,
          enableSuggestions: false,
          inputFormatters: callsignFormatters(),
          onSubmitted: (_) => onSubmitted?.call(),
          onTapOutside: (_) => FocusManager.instance.primaryFocus?.unfocus(),
        ),
        // The choices belong to the box: tapping one is not tapping outside it.
        TextFieldTapRegion(child: ListenableBuilder(listenable: controller, builder: (context, _) => _meaning(context))),
      ],
    );
  }

  Widget _meaning(BuildContext context) {
    final text = controller.text.trim();
    if (text.isEmpty) return const SizedBox.shrink();
    final soft = TextStyle(fontSize: 12, color: context.colours.soft);
    if (RegExp(r'^[0-9]+$').hasMatch(text)) {
      final id = int.tryParse(text);
      if (id == null) return const SizedBox.shrink();
      final person = session.who(id);
      return person == null ? const SizedBox.shrink() : Text('${person.call}  ${person.name}', maxLines: 1, overflow: TextOverflow.ellipsis, style: soft);
    }
    if (session.listing.count == 0) return Text('Callsigns need the list: see Settings. Type the ID.', style: soft);
    if (text.length < 3) return Text('Type at least 3 characters.', style: soft);
    final found = session.find(text);
    if (found.isEmpty) return Text('No such callsign in the list.', style: soft);
    final upper = text.toUpperCase();
    final exact = found.where((p) => p.call == upper).toList();
    final chosen = exact.length == 1 ? exact.single.id : null;
    if (chosen != null && found.length == 1) {
      return Text(identity(found.single)!, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft);
    }
    // Ask, after this frame, whether those offered are on.
    if (session.online) WidgetsBinding.instance.addPostFrameCallback((_) => session.ask(found.map((p) => p.id)));
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (chosen == null) Text('Choose one:', style: soft),
        ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 160),
          child: SingleChildScrollView(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final p in found)
                  Material(
                    color: context.colours.page,
                    shape: Border(bottom: BorderSide(color: context.colours.rule)),
                    child: InkWell(
                      onTap: () => controller.text = '${p.id}',
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Row(spacing: 6, children: [
                              PresenceMark(session.isOn(p.id)),
                              Flexible(child: Text('${p.call}  ${p.id}', maxLines: 1, overflow: TextOverflow.ellipsis, style: mono.copyWith(fontSize: 13, fontWeight: FontWeight.w700))),
                            ]),
                            if (p.name.isNotEmpty || p.place.isNotEmpty)
                              Text([p.name, p.place].where((s) => s.isNotEmpty).join(' · '), maxLines: 1, overflow: TextOverflow.ellipsis, style: soft),
                          ],
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

/// A box for a talkgroup, by number or by part of its name. Underneath it names
/// the number, or lists the talkgroups that fit what was typed, all of them while
/// nothing is typed. Tapping one puts its number in the box.
class GroupField extends StatelessWidget {
  const GroupField(this.session, this.controller, {super.key, required this.fieldKey, required this.label, this.helper, this.error, this.autofocus = false, this.onChanged, this.onSubmitted});

  final Session session;
  final TextEditingController controller;
  final Key fieldKey;
  final String label;
  final String? helper;
  final String? error;
  final bool autofocus;
  final VoidCallback? onChanged;
  final VoidCallback? onSubmitted;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 4,
      children: [
        TextField(
          key: fieldKey,
          controller: controller,
          autofocus: autofocus,
          style: mono.copyWith(fontSize: 16),
          decoration: boxed(context, label, helper: helper).copyWith(errorText: error),
          autocorrect: false,
          enableSuggestions: false,
          inputFormatters: [FilteringTextInputFormatter.allow(RegExp(r"[A-Za-z0-9 ./'&()-]")), LengthLimitingTextInputFormatter(40)],
          onChanged: (_) => onChanged?.call(),
          onSubmitted: (_) => onSubmitted?.call(),
          onTapOutside: (_) => FocusManager.instance.primaryFocus?.unfocus(),
        ),
        // The choices belong to the box: tapping one is not tapping outside it.
        TextFieldTapRegion(child: ListenableBuilder(listenable: controller, builder: (context, _) => _choices(context))),
      ],
    );
  }

  Widget _choices(BuildContext context) {
    final text = controller.text.trim();
    final soft = TextStyle(fontSize: 12, color: context.colours.soft);
    if (session.groupListing.count == 0) {
      return Text('The talkgroup list is not loaded (see Settings). Type the number.', style: soft);
    }
    if (RegExp(r'^[0-9]+$').hasMatch(text)) {
      final id = int.tryParse(text);
      final name = id == null ? null : session.groupName(id);
      if (name != null) return Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft);
    }
    final found = session.findGroups(text);
    if (found.isEmpty) return Text('No such talkgroup in the list.', style: soft);
    if (found.length == 1 && controller.text.trim() == '${found.single.id}') {
      return Text(found.single.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft);
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(text.isEmpty ? 'Or choose one:' : 'Choose one:', style: soft),
        ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 200),
          child: ListView(
            key: const Key('group-choices'),
            shrinkWrap: true,
            children: [
              for (final g in found)
                Material(
                  color: context.colours.page,
                  shape: Border(bottom: BorderSide(color: context.colours.rule)),
                  child: InkWell(
                    onTap: () {
                      controller.text = '${g.id}';
                      onChanged?.call();
                    },
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 5),
                      child: Row(spacing: 10, children: [
                        SizedBox(width: 72, child: Text('${g.id}', style: mono.copyWith(fontSize: 13, fontWeight: FontWeight.w700))),
                        Expanded(child: Text(g.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13))),
                      ]),
                    ),
                  ),
                ),
            ],
          ),
        ),
      ],
    );
  }
}
