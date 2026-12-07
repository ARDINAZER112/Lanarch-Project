# Lanarch live root shell initialization
if [[ $- == *i* ]]; then
    export PS1='\[\e[1;36m\]\u@\h\[\e[0m\]:\[\e[1;34m\]\w\[\e[0m\]\$ '
    if command -v lanarchctl >/dev/null 2>&1; then
        lanarchctl banner
    fi
fi
