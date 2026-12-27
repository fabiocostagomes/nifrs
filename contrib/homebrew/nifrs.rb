class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.13.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.13.0/nifrs-v0.13.0-aarch64-apple-darwin.tar.gz"
      sha256 "2e389e4f7bb75e5beaeed3393f3365d7144e7f9f132162a37b116133baba5e06"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.13.0/nifrs-v0.13.0-x86_64-apple-darwin.tar.gz"
      sha256 "3158fffa81b303a94e386bf7fcbb78cffe099dfa8d28dae971a202b7ae4e9330"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.13.0/nifrs-v0.13.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "72c72766976f45e9e77c9c3dbc62ebab7beb908859d0d0fe1d4c2a921e3e8edb"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.13.0/nifrs-v0.13.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "06236cdf2baf026b8bf2b50f79059c2a71e914174cbfa472fab987f7a372fc3c"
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
