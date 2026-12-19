package app.tandem.android

import android.app.Application
import app.tandem.android.core.Core

class TandemApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Core.init(this)
    }
}
