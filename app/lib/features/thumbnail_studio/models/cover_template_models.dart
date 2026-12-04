import 'package:flutter/material.dart';

enum CoverTemplateId {
  beritaPutih,
  kartuPop,
  socialFeed,
  mediaViu,
  editorial,
  split2Foto,
}

extension CoverTemplateIdX on CoverTemplateId {
  String get id => switch (this) {
        CoverTemplateId.beritaPutih => 'berita_putih',
        CoverTemplateId.kartuPop => 'kartu_pop',
        CoverTemplateId.socialFeed => 'social_feed',
        CoverTemplateId.mediaViu => 'media_viu',
        CoverTemplateId.editorial => 'editorial',
        CoverTemplateId.split2Foto => 'split_2_foto',
      };

  String get label => switch (this) {
        CoverTemplateId.beritaPutih => 'Berita Putih',
        CoverTemplateId.kartuPop => 'Kartu Pop',
        CoverTemplateId.socialFeed => 'Social Feed',
        CoverTemplateId.mediaViu => 'Media Viu',
        CoverTemplateId.editorial => 'Editorial',
        CoverTemplateId.split2Foto => 'Split 2 Foto',
      };

  Color get defaultAccent => switch (this) {
        CoverTemplateId.beritaPutih => const Color(0xFFEAB308),
        CoverTemplateId.kartuPop => const Color(0xFF2563EB),
        CoverTemplateId.socialFeed => const Color(0xFF38BDF8),
        CoverTemplateId.mediaViu => const Color(0xFFEA580C),
        CoverTemplateId.editorial => const Color(0xFFEF4444),
        CoverTemplateId.split2Foto => const Color(0xFFF59E0B),
      };
}

@immutable
class CoverTransform {
  const CoverTransform({
    this.photoOffset = Offset.zero,
    this.photoScale = 1.0,
    this.cardOffset = Offset.zero,
    this.ringCenter = const Offset(0.32, 0.24),
    this.ringRadius = 0.13,
    this.showFocusRing = false,
  });

  static const identity = CoverTransform();

  /// Geseran foto dalam fraksi kanvas (-0.5..0.5).
  final Offset photoOffset;
  final double photoScale;

  /// Geseran blok teks / kartu dalam fraksi kanvas.
  final Offset cardOffset;

  /// Lingkaran fokus opsional (seperti di Berita Putih & Kartu Pop).
  final Offset ringCenter;
  final double ringRadius;
  final bool showFocusRing;

  CoverTransform copyWith({
    Offset? photoOffset,
    double? photoScale,
    Offset? cardOffset,
    Offset? ringCenter,
    double? ringRadius,
    bool? showFocusRing,
  }) {
    return CoverTransform(
      photoOffset: photoOffset ?? this.photoOffset,
      photoScale: photoScale ?? this.photoScale,
      cardOffset: cardOffset ?? this.cardOffset,
      ringCenter: ringCenter ?? this.ringCenter,
      ringRadius: ringRadius ?? this.ringRadius,
      showFocusRing: showFocusRing ?? this.showFocusRing,
    );
  }
}

@immutable
class CoverSpec {
  const CoverSpec({
    required this.template,
    required this.headline,
    required this.primaryImage,
    this.secondaryImage,
    this.channelName = 'CLIPFORGE',
    this.channelHandle = '@clipforge',
    this.categoryTag = 'HIGHLIGHT',
    this.accentColor,
    this.highlightWordIndex,
    this.darkCardVariant = false,
    this.transform = CoverTransform.identity,
  });

  final CoverTemplateId template;
  final String headline;
  final ImageProvider primaryImage;
  final ImageProvider? secondaryImage;
  final String channelName;
  final String channelHandle;
  final String categoryTag;
  final Color? accentColor;

  /// Indeks kata yang di-highlight otomatis (null = pilih kata bermakna terpanjang).
  final int? highlightWordIndex;

  /// Khusus Kartu Pop: false = kartu putih bersih, true = kartu gelap/crimson editorial.
  final bool darkCardVariant;
  final CoverTransform transform;

  Color get effectiveAccent => accentColor ?? template.defaultAccent;

  CoverSpec copyWith({
    CoverTemplateId? template,
    String? headline,
    ImageProvider? primaryImage,
    ImageProvider? secondaryImage,
    String? channelName,
    String? channelHandle,
    String? categoryTag,
    Color? accentColor,
    int? highlightWordIndex,
    bool? darkCardVariant,
    CoverTransform? transform,
  }) {
    return CoverSpec(
      template: template ?? this.template,
      headline: headline ?? this.headline,
      primaryImage: primaryImage ?? this.primaryImage,
      secondaryImage: secondaryImage ?? this.secondaryImage,
      channelName: channelName ?? this.channelName,
      channelHandle: channelHandle ?? this.channelHandle,
      categoryTag: categoryTag ?? this.categoryTag,
      accentColor: accentColor ?? this.accentColor,
      highlightWordIndex: highlightWordIndex ?? this.highlightWordIndex,
      darkCardVariant: darkCardVariant ?? this.darkCardVariant,
      transform: transform ?? this.transform,
    );
  }
}
