class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.9.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.9.0/nifrs-v0.9.0-aarch64-apple-darwin.tar.gz"
      sha256 "46cb4f7fe7373545f6188d11138f8d1df83c8711f1374f642c714b48d864206b"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.9.0/nifrs-v0.9.0-x86_64-apple-darwin.tar.gz"
      sha256 "c226a55c348ebefc3b6799604c7e068675af786060ffa7db08d7f3782ba51c31"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.9.0/nifrs-v0.9.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "77f678954d3fa576181f671318896e878aabe3dfa5a01b17ddf1c2cbbd0b637f"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.9.0/nifrs-v0.9.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "fb184e58e28bcd808790318e22ec0799bc2e6caead99b2ee527ec2e0a61ab22f"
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
