import java.nio.file.Files
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import uniffi.tandem_ffi.*

class MemFiles : ReceivedFiles {
    private val data = HashMap<String, ByteArray>()
    override fun begin(id: String, name: String, size: ULong, mime: String?): ULong = (data[id]?.size ?: 0).toULong()
    override fun writeAt(id: String, offset: ULong, data: ByteArray) { this.data[id] = (this.data[id] ?: ByteArray(0)).copyOf(offset.toInt()) + data }
    override fun readPartial(id: String, offset: ULong, len: UInt): ByteArray = data[id]!!.copyOfRange(offset.toInt(), minOf(data[id]!!.size, (offset + len).toInt()))
    override fun finish(id: String, ok: Boolean): String? = if (ok) "content://jvm/$id" else null
}

fun main(args: Array<String>) = runBlocking {
    val code = args.firstOrNull() ?: error("usage: Check <pairing code>")
    val events = mutableListOf<String>()
    val listener = object : Listener {
        override fun onLink(peer: PeerInfo) { events += "link ${peer.link}"; println("  [callback] onLink ${peer.name}: ${peer.link}") }
        override fun onIncoming(peer: PeerInfo, msg: Incoming) { println("  [callback] onIncoming $msg") }
        override fun onTransfer(t: Transfer) { println("  [callback] onTransfer ${t.name} ${t.status}") }
        override fun onHistory(e: HistoryEntry) { events += "history"; println("  [callback] onHistory ${e.kind} '${e.title}'") }
        override fun onPaired(peer: PeerInfo) {}
        override fun onUnpaired(peer: PeerInfo) {}
    }
    val dir = Files.createTempDirectory("tandem-jvm").toString()
    val node = startNode(dir, "JVM Phone", 30u, MemFiles(), listener)
    println("1. startNode (suspend) OK, device name = ${node.deviceName()}")

    try {
        node.pair("not a code")
        error("expected failure")
    } catch (e: TandemException.Failed) {
        println("2. error mapping OK: \"${e.message}\"")
    }

    val pc = node.pair(code)
    println("3. pair OK: ${pc.name}, windows=${pc.isWindows}, link=${pc.link}")
    val d = node.sendClipboardText("hello from Kotlin via JNA")
    println("4. sendClipboardText -> $d")
    node.sendInput(Input.Key(Key.Enter, 0u))
    node.sendInput(Input.Move(1.5f, -2f))
    delay(600)
    val h = node.history("", null, 10u)
    println("5. history: ${h.size} entr${if (h.size == 1) "y" else "ies"} -> ${h.map { it.title }}")
    println("6. peers(): ${node.peers().map { "${it.name}/${it.link}" }}")
    check(events.any { it.startsWith("link CONNECTED_LAN") }) { "no CONNECTED_LAN callback" }
    check(h.isNotEmpty())
    node.shutdown()
    println("ALL CHECKS PASSED")
}
