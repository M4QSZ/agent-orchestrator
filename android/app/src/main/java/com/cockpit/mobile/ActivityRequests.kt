package com.cockpit.mobile

// All startActivityForResult calls return to the same CockpitActivity callback.
// Permission requests use a separate callback and numbering space.
internal const val REQUEST_DICTATION = 7041
internal const val REQUEST_QR_SCAN = 7042
internal const val REQUEST_ATTACH_PICK = 7043
internal const val REQUEST_WALLPAPER_PICK = 7044
