// GPS position for visit proof. Never blocks the agent: no permission, no
// signal or a slow fix simply means the visit is saved without a position.

import 'package:geolocator/geolocator.dart';

class Position6 {
  Position6(this.latitudeE6, this.longitudeE6, this.accuracyM);

  /// Degrees × 1,000,000 (integers, no floating point leaves this file).
  final int latitudeE6;
  final int longitudeE6;
  final int accuracyM;
}

abstract class Locator {
  Future<Position6?> current();
}

class NoLocator implements Locator {
  @override
  Future<Position6?> current() async => null;
}

class DeviceLocator implements Locator {
  @override
  Future<Position6?> current() async {
    try {
      if (!await Geolocator.isLocationServiceEnabled()) return null;
      var permission = await Geolocator.checkPermission();
      if (permission == LocationPermission.denied) {
        permission = await Geolocator.requestPermission();
      }
      if (permission == LocationPermission.denied ||
          permission == LocationPermission.deniedForever) {
        return null;
      }
      final p = await Geolocator.getCurrentPosition(
        locationSettings: const LocationSettings(
          accuracy: LocationAccuracy.high,
          timeLimit: Duration(seconds: 6),
        ),
      );
      return toPosition6(p.latitude, p.longitude, p.accuracy);
    } catch (_) {
      return null;
    }
  }
}

/// Convert platform degrees to integer microdegrees, rejecting nonsense.
Position6? toPosition6(double lat, double lng, double accuracy) {
  final latE6 = (lat * 1000000).round();
  final lngE6 = (lng * 1000000).round();
  if (latE6.abs() > 90000000 || lngE6.abs() > 180000000) return null;
  return Position6(
    latE6,
    lngE6,
    accuracy.isFinite ? accuracy.round().clamp(0, 100000) : 0,
  );
}
