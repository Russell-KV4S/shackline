/// Casting: playing what is received on a Google Cast device on this network.
library;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'session.dart';
import 'theme.dart';

/// On the top bar while connected: opens the list of devices.
class CastToggle extends StatelessWidget {
  const CastToggle(this.session, {super.key});

  final Session session;

  @override
  Widget build(BuildContext context) {
    final cast = session.cast;
    return IconButton(
      key: const Key('cast'),
      icon: Icon(cast.active ? Icons.cast_connected : Icons.cast, size: 20),
      color: cast.state == 'casting' ? Brand.green : context.colours.onBar,
      tooltip: cast.active ? 'Casting to ${cast.device}' : 'Cast',
      onPressed: () {
        // Nothing stays on the air behind another screen.
        session.release();
        showDialog<void>(context: context, builder: (_) => _CastDialog(session));
      },
    );
  }
}

class _CastDialog extends StatefulWidget {
  const _CastDialog(this.session);

  final Session session;

  @override
  State<_CastDialog> createState() => _CastDialogState();
}

class _CastDialogState extends State<_CastDialog> {
  final _address = TextEditingController();

  Session get session => widget.session;

  @override
  void initState() {
    super.initState();
    session.addListener(_watch);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) session.searchCast();
    });
  }

  @override
  void dispose() {
    session.removeListener(_watch);
    _address.dispose();
    super.dispose();
  }

  /// A call must not ring unseen behind this, and there is no casting once disconnected.
  void _watch() {
    if (session.call.phase != Phase.incoming && session.open) return;
    final route = ModalRoute.of(context);
    if (route != null && route.isCurrent) Navigator.pop(context);
  }

  void _byAddress() {
    final text = _address.text.trim();
    if (text.isNotEmpty) session.startCast(text);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final cast = session.cast;
        return AlertDialog(
          title: const Text('Cast received audio'),
          scrollable: true,
          content: SizedBox(
            width: 420,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: 8,
              children: [
                if (cast.active) ..._session(cast),
                if (cast.problem != null) Text(cast.problem!, style: TextStyle(color: context.colours.red, fontWeight: FontWeight.w600)),
                Row(
                  children: [
                    Expanded(child: Text(cast.searching ? 'Looking for devices…' : 'Devices on this network', style: const TextStyle(fontWeight: FontWeight.w700))),
                    TextButton(onPressed: cast.searching ? null : session.searchCast, child: const Text('Search again')),
                  ],
                ),
                if (cast.devices.isEmpty && !cast.searching) Text('None found. A device can also be given by its IP address.', style: TextStyle(color: context.colours.soft)),
                for (final d in cast.devices)
                  ListTile(
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    leading: const Icon(Icons.cast, size: 18),
                    title: Text(d.name),
                    subtitle: Text('${d.model.isEmpty ? 'Cast device' : d.model}, ${d.address}'),
                    onTap: () => session.startCast(d.address, port: d.port, name: d.name),
                  ),
                Row(
                  spacing: 8,
                  children: [
                    Expanded(
                      child: TextField(
                        key: const Key('cast-address'),
                        controller: _address,
                        style: mono,
                        decoration: boxed(context, 'IP address'),
                        inputFormatters: [FilteringTextInputFormatter.allow(RegExp(r'[0-9.]'))],
                        onSubmitted: (_) => _byAddress(),
                      ),
                    ),
                    OutlinedButton(onPressed: _byAddress, child: const Text('Cast')),
                  ],
                ),
                Text(
                  'The device plays a few seconds behind. It is silent while your microphone is open, and a full duplex call is also heard on this computer. '
                  'If Windows asks, allow Shackline on private networks, or the device cannot fetch the audio.',
                  style: TextStyle(color: context.colours.soft, fontSize: 13),
                ),
              ],
            ),
          ),
          actions: [TextButton(onPressed: () => Navigator.pop(context), child: const Text('Close'))],
        );
      },
    );
  }

  List<Widget> _session(CastStatus cast) => [
        Text(cast.state == 'casting' ? 'Casting to ${cast.device}' : 'Connecting to ${cast.device}…', style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
        SwitchListTile(
          key: const Key('cast-here'),
          contentPadding: EdgeInsets.zero,
          title: const Text('Also play on this computer'),
          subtitle: const Text('The two will not be in step.'),
          value: cast.here,
          onChanged: session.setCastHere,
        ),
        Align(
          alignment: Alignment.centerLeft,
          child: FilledButton(onPressed: session.stopCast, child: const Text('Stop casting')),
        ),
        Divider(height: 16, color: context.colours.rule),
      ];
}
