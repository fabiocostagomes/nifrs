class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.11.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.11.1/nifrs-v0.11.1-aarch64-apple-darwin.tar.gz"
      sha256 "3eed0324e942fc8ca86f35e951b16cd3674a4463f66f0ca47995ea8f16d84f00"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.11.1/nifrs-v0.11.1-x86_64-apple-darwin.tar.gz"
      sha256 "b7998dd669f1008fe888f16884a6009efe074a671ed8e58393317d89853ce9f8"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.11.1/nifrs-v0.11.1-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "f779f2e855ee4bc346c647e5a5dd376715172c0bf847514c64bdaa8a662c93ee"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.11.1/nifrs-v0.11.1-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "d2d57be7565a23f599fe1a2c95911b7be7651b0b32b51c2b2d8fe5e58f05b799"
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
