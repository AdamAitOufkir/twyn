//! Two-terminal demo of Stage 1.
//!
//!   terminal 1:  cargo run -p tandem-core --example demo -- pc
//!   terminal 2:  cargo run -p tandem-core --example demo -- phone "<code printed by the pc>"
//!
//! The "pc" prints the text that will go into the QR code, accepts one pairing,
//! then prints whatever the "phone" sends. Type lines in terminal 2 to send them
//! as clipboard items over the encrypted channel.

use tandem_core::protocol::{ClipboardContent, ClipboardItem};
use tandem_core::*;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("pc") => pc().await,
        Some("phone") if args.len() == 2 => phone(&args[1]).await,
        _ => {
            eprintln!("usage: demo pc | demo phone <pairing code>");
            Ok(())
        }
    }
}

async fn pc() -> Result<()> {
    let me = Identity::generate("Demo PC", Platform::Windows)?;
    let listener = TcpListener::bind("127.0.0.1:47800").await?;
    let mut host = PairingHost::new(&me, vec![listener.local_addr()?], None)?;
    println!("Pairing code (this is what the QR encodes):\n\n{}\n", host.qr_string());

    let (stream, from) = listener.accept().await?;
    let mut t = StreamTransport::new(stream);
    if read_preamble(&mut t).await? != Preamble::Pairing {
        return Err(Error::Protocol("expected pairing"));
    }
    let (peer, mut ch) = accept_pairing(t, &me, &mut host, None).await?;
    println!("Paired with {} ({:?}) from {from}", peer.info.name, peer.info.platform);
    println!("Relay room id would be {}", peer.pair_secret.room_id());
    loop {
        match ch.recv().await {
            Ok(Message::Clipboard(c)) => {
                if let ClipboardContent::Text(t) = c.content {
                    println!("clipboard <- {t}");
                }
            }
            Ok(other) => println!("<- {other:?}"),
            Err(Error::Closed) => {
                println!("phone disconnected");
                return Ok(());
            }
            Err(e) => return Err(e),
        }
    }
}

async fn phone(code: &str) -> Result<()> {
    let me = Identity::generate("Demo Phone", Platform::Android)?;
    let offer = PairingOffer::from_qr_string(code)?;
    let stream = TcpStream::connect(offer.lan_addrs[0]).await?;
    stream.set_nodelay(true)?;
    let (peer, mut ch) = pair_with_offer(StreamTransport::new(stream), &me, &offer).await?;
    println!("Paired with {}. Type lines to send them as clipboard items, Ctrl+C to quit.", peer.info.name);
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        ch.send(&Message::Clipboard(ClipboardItem {
            id: [0; 16],
            copied_at_ms: now_ms(),
            content: ClipboardContent::Text(line),
        }))
        .await?;
    }
    Ok(())
}
