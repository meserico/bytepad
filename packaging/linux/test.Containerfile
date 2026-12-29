FROM docker.io/library/ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive LANG=C LC_ALL=C
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends \
    xvfb x11-utils imagemagick libgl1 libegl1 libgl1-mesa-dri libfontconfig1 \
    && rm -rf /var/lib/apt/lists/*
