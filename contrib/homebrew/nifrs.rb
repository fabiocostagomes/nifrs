class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.14.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.14.0/nifrs-v0.14.0-aarch64-apple-darwin.tar.gz"
      sha256 "1930b4d0a5749ec7664c201fb430019aac8e5a1986cb8e553d109efb03bf53db"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.14.0/nifrs-v0.14.0-x86_64-apple-darwin.tar.gz"
      sha256 "e7d17638a306fca657a8258f227b2739b017a2817735a95f8fea3f4ded0a377f"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.14.0/nifrs-v0.14.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "2797f84eabc35c960976b3624a4db0195c62ed62c831265763d7e4944daccc90"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.14.0/nifrs-v0.14.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "ba2089b253e71cc006a253e97d8ce47593147a847f056ce09b06422d52c7b7e0"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md", "DM-SANS-OFL.txt"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
