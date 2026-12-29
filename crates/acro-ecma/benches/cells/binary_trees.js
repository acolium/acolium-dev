function t(d){return d?{l:t(d-1),r:t(d-1)}:{l:null,r:null};}function c(n){return n.l?1+c(n.l)+c(n.r):1;}function run(){let s=0;for(let i=0;i<30;i++)s+=c(t(11));return s;}run()
