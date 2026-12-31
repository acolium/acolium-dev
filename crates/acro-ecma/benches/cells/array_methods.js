function run(){let s=0;const a=[5,3,8,1,9,2];for(let i=0;i<20000;i++){s+=a.indexOf(9)+a.slice(1,4).length+a.concat([i]).length+(a.includes(2)?1:0)+a.join('').length;}return s;}run()
