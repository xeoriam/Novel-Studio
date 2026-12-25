_novel_studio() {
    local cur="${COMP_WORDS[COMP_CWORD]}"
    COMPREPLY=( $(compgen -W "--doctor --version --help --contrast-audit --check-update" -- "$cur") )
}
complete -F _novel_studio novel-studio
