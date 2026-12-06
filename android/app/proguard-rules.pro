-keep class app.urbudget.nativeapp.NativeBridge { *; }
-keep class app.urbudget.SecretStore { public static *; }
# Glance tells one kind of widget from another by its class's name (GlanceAppWidgetManager keeps
# which receiver draws which class). Left alone, R8 merges the ten widgets (widgets/Widgets.kt)
# into one class, and a redraw then turns every placed widget into the same kind.
-keepnames class * extends androidx.glance.appwidget.GlanceAppWidget

# The keypad's keys and The usual's buttons run callbacks Glance makes from their class's name.
-keep class * implements androidx.glance.appwidget.action.ActionCallback { <init>(); }
