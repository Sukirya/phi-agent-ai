package com.sukirya.phi

import android.Manifest
import android.content.ContentUris
import android.content.pm.PackageManager
import android.os.Build
import android.provider.MediaStore
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import android.util.Size
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream

/** Bounded, permission-gated recent-photo thumbnails; originals stay in MediaStore. */
object RecentPhotos {
  const val REQUEST = 1003

  fun read(activity: MainActivity, request: Boolean): String {
    val permission = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_IMAGES
      else Manifest.permission.READ_EXTERNAL_STORAGE
    val granted = activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED ||
      (Build.VERSION.SDK_INT >= 34 && activity.checkSelfPermission(
        Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED) == PackageManager.PERMISSION_GRANTED)
    if (!granted) {
      if (request) activity.runOnUiThread {
        val permissions = if (Build.VERSION.SDK_INT >= 34)
          arrayOf(permission, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED) else arrayOf(permission)
        activity.requestPermissions(permissions, REQUEST)
      }
      return JSONObject().put("authorized", false).put("photos", JSONArray()).toString()
    }
    val photos = JSONArray()
    val resolver = activity.contentResolver
    val collection = MediaStore.Images.Media.EXTERNAL_CONTENT_URI
    val thumbPx = (120 * activity.resources.displayMetrics.density).toInt().coerceIn(256, 480)
    resolver.query(collection, arrayOf(MediaStore.Images.Media._ID), null, null,
      "${MediaStore.Images.Media.DATE_ADDED} DESC")?.use { cursor ->
      var scanned = 0
      while (scanned++ < 48 && photos.length() < 24 && cursor.moveToNext()) {
        val uri = ContentUris.withAppendedId(collection, cursor.getLong(0))
        try {
          val bitmap = if (Build.VERSION.SDK_INT >= 29) resolver.loadThumbnail(uri, Size(thumbPx, thumbPx), null)
          else {
            val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
            options.inSampleSize = (maxOf(options.outWidth, options.outHeight) / thumbPx).coerceAtLeast(1)
            options.inJustDecodeBounds = false
            resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
          }
          if (bitmap != null) {
            val output = ByteArrayOutputStream()
            bitmap.compress(Bitmap.CompressFormat.JPEG, 88, output)
            bitmap.recycle()
            photos.put(JSONObject().put("uri", uri.toString()).put("thumbnail",
              "data:image/jpeg;base64," + Base64.encodeToString(output.toByteArray(), Base64.NO_WRAP)))
          }
        } catch (_: Exception) { /* Deleted or cloud-only images do not block the gallery. */ }
      }
    }
    return JSONObject().put("authorized", true).put("photos", photos).toString()
  }
}
