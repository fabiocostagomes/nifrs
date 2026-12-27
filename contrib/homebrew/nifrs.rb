class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.11.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.11.0/nifrs-v0.11.0-aarch64-apple-darwin.tar.gz"
      sha256 "17168810f51d4bb69cb65d5a93c5d603e267b315045f44d58b3912463c715290"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.11.0/nifrs-v0.11.0-x86_64-apple-darwin.tar.gz"
      sha256 "7535132edbcfa562ac956b673d5af3a8370db46608f8ea1b6650dcf478fdaf6a"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.11.0/nifrs-v0.11.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "c64d58f96794e26fc059c62d6f255cccdc3469142d9cec3bf3c121a1e6f65434"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.11.0/nifrs-v0.11.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "b52579f9984ca1a2c8c58438f749b6d5ed946598e9e370f0035d20304c6d59e2"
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
