package app.urbudget.nativeapp

import org.json.JSONObject

/** Mirror the engine's authoring floor. Existing newer files stay usable. */
internal val JSONObject?.supportsPlans: Boolean get() = (this?.optInt("schemaVersion") ?: 0) >= 3
internal val JSONObject?.supportsDeposits: Boolean get() = (this?.optInt("schemaVersion") ?: 0) >= 5
