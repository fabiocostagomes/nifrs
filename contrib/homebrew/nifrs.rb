class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.16.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.16.0/nifrs-v0.16.0-aarch64-apple-darwin.tar.gz"
      sha256 "57bf099b926efdcedcb42aac861a0d75820213601010b7267c2e0b4bc971f019"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.16.0/nifrs-v0.16.0-x86_64-apple-darwin.tar.gz"
      sha256 "3076ef32d7370a08a71552223ed012b290ef6f8289d1a43b00da95120e69aee3"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.16.0/nifrs-v0.16.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "a252d0afe58413636d9f112092512f55cc53eb421696dc44ad11128c3d85b70d"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.16.0/nifrs-v0.16.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "edfb10370fd4eac247350e77465266e0cf2f58fcc70432f1b62f3c46fbd812ab"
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
