package app.tandem.android.core

import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.wifi.WifiNetworkSpecifier
import java.net.Inet4Address
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/**
 * "No network" path: join the PC's Wi-Fi Direct access point (credentials came
 * with pairing). Android asks the user to confirm once; the link lasts until
 * the user ends it or walks away.
 */
object DirectLink {
    enum class State { Off, Asking, Connected, Failed }

    private val _state = MutableStateFlow(State.Off)
    val state: StateFlow<State> = _state
    private var callback: ConnectivityManager.NetworkCallback? = null

    fun available(): Boolean = Core.node.value?.directWifi() != null

    fun start() {
        val creds = Core.node.value?.directWifi() ?: return
        stop()
        val cm = Core.ctx.getSystemService(ConnectivityManager::class.java)
        val spec = WifiNetworkSpecifier.Builder().setSsid(creds.ssid).setWpa2Passphrase(creds.passphrase).build()
        val req = NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .removeCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .setNetworkSpecifier(spec)
            .build()
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                // Our sockets live in Rust, so route the whole process over this
                // network while it's up (it has no internet anyway).
                cm.bindProcessToNetwork(network)
                _state.value = State.Connected
            }

            override fun onLinkPropertiesChanged(network: Network, lp: LinkProperties) {
                val gw = lp.dhcpServerAddress ?: lp.routes.firstOrNull { it.isDefaultRoute && it.gateway is Inet4Address }?.gateway
                if (gw is Inet4Address) {
                    runCatching { Core.node.value?.addCandidate("${gw.hostAddress}:47800") }
                    Core.scope.launch { Core.node.value?.networkChanged() }
                }
            }

            override fun onUnavailable() {
                _state.value = State.Failed
                callback = null
            }

            override fun onLost(network: Network) {
                cm.bindProcessToNetwork(null)
                _state.value = State.Off
            }
        }
        callback = cb
        _state.value = State.Asking
        cm.requestNetwork(req, cb, 60_000)
    }

    fun stop() {
        val cm = Core.ctx.getSystemService(ConnectivityManager::class.java)
        callback?.let { runCatching { cm.unregisterNetworkCallback(it) } }
        callback = null
        cm.bindProcessToNetwork(null)
        if (_state.value != State.Off) _state.value = State.Off
    }
}
