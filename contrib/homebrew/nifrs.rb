class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.3.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.3.0/nifrs-v0.3.0-aarch64-apple-darwin.tar.gz"
      sha256 "cc6fa1d2f9d477db72679f4b591f094a8aae9a1f04d980d1038becd78dd58a5a"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.3.0/nifrs-v0.3.0-x86_64-apple-darwin.tar.gz"
      sha256 "f152c90f9548ad9bbf365a1eed3406e21945cd0daf2fa34be06554a47d11e89c"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.3.0/nifrs-v0.3.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "762dba5cf5cb91abd36ef44416e0acf4ab9831bfd4fa8c508bad1b37f49b2fd1"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.3.0/nifrs-v0.3.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "d9debdea527de13132d3bafb8dcafc12eeff3ad5d4b593d81a43d8dccd053717"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
