class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.17.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.17.0/nifrs-v0.17.0-aarch64-apple-darwin.tar.gz"
      sha256 "77330fc15283625e5d93553b3bd7d76337505ac702cfdea574f132397d34affa"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.17.0/nifrs-v0.17.0-x86_64-apple-darwin.tar.gz"
      sha256 "ff797cb0e72013579842912bde194c60623cb3dd2d4112180503c317630a676b"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.17.0/nifrs-v0.17.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "c4e2de017ea21aebeb447e80bf17cbb3dc83b1c8592cff2a66a060183e61ea14"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.17.0/nifrs-v0.17.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "41312d7967d2c74ba187bf628738edb3e40a7e2753ec3c7cdad454047170ef50"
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
