(()=>{ let n=0; for(let i=0;i<400000;i++){switch(i%7){case 0:n+=1;break;case 1:n+=2;break;case 5:n+=3;break;default:n+=4}} return n; })()
