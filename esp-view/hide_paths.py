# Keeps the builder's user name out of the public binary (compilers store source paths).
Import("env")

packages = env.subst("$PROJECT_PACKAGES_DIR").replace("\\", "/")
env.Append(CCFLAGS=[f"-ffile-prefix-map={packages}=packages"])
